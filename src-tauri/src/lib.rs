mod backup;
mod chave;
mod cidade;
mod cpf;
mod datas;
mod db;
mod relatorio;
mod valor;

use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_clipboard_manager::ClipboardExt;

pub struct Estado {
    db: Mutex<rusqlite::Connection>,
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Config {
    nome: String,
    cpf: String,
    pix: String,
    /// "auto", "claro" ou "escuro"
    #[serde(default)]
    tema: String,
    /// Inclui a chave NF-e de cada cupom no relatório.
    #[serde(default)]
    incluir_chave: bool,
}

fn erro_banco(e: rusqlite::Error) -> String {
    format!("Erro no banco de dados: {e}")
}

#[tauri::command]
fn obter_config(estado: State<Estado>) -> Result<Config, String> {
    let conn = estado.db.lock().map_err(|_| "Banco indisponível".to_string())?;
    Ok(Config {
        nome: db::ler_config(&conn, "nome").map_err(erro_banco)?,
        cpf: db::ler_config(&conn, "cpf").map_err(erro_banco)?,
        pix: db::ler_config(&conn, "pix").map_err(erro_banco)?,
        tema: db::ler_config(&conn, "tema").map_err(erro_banco)?,
        incluir_chave: incluir_chave(&conn)?,
    })
}

fn incluir_chave(conn: &rusqlite::Connection) -> Result<bool, String> {
    Ok(db::ler_config(conn, "incluir_chave").map_err(erro_banco)? == "1")
}

#[tauri::command]
fn salvar_incluir_chave(estado: State<Estado>, ativo: bool) -> Result<(), String> {
    let conn = banco(&estado)?;
    db::gravar_config(&conn, "incluir_chave", if ativo { "1" } else { "0" }).map_err(erro_banco)
}

#[tauri::command]
fn salvar_tema(estado: State<Estado>, tema: String) -> Result<(), String> {
    if !matches!(tema.as_str(), "auto" | "claro" | "escuro") {
        return Err("Tema inválido.".into());
    }
    let conn = banco(&estado)?;
    db::gravar_config(&conn, "tema", &tema).map_err(erro_banco)
}

#[tauri::command]
fn salvar_config(estado: State<Estado>, config: Config) -> Result<Config, String> {
    let nome = config.nome.split_whitespace().collect::<Vec<_>>().join(" ");
    let pix = config.pix.trim().to_string();

    if nome.is_empty() {
        return Err("Informe seu nome.".into());
    }
    if !cpf::valido(&config.cpf) {
        return Err("CPF inválido. Confira os 11 dígitos.".into());
    }
    if pix.is_empty() {
        return Err("Informe sua chave Pix.".into());
    }

    let salvo = Config {
        nome,
        cpf: cpf::formatar(&config.cpf),
        pix,
        tema: config.tema.clone(),
        incluir_chave: config.incluir_chave,
    };

    let mut conn = estado.db.lock().map_err(|_| "Banco indisponível".to_string())?;
    let tx = conn.transaction().map_err(erro_banco)?;
    db::gravar_config(&tx, "nome", &salvo.nome).map_err(erro_banco)?;
    db::gravar_config(&tx, "cpf", &salvo.cpf).map_err(erro_banco)?;
    db::gravar_config(&tx, "pix", &salvo.pix).map_err(erro_banco)?;
    tx.commit().map_err(erro_banco)?;

    Ok(salvo)
}

#[derive(Serialize)]
pub struct Analise {
    chave: String,
    cnpj: String,
    existente: Option<db::Lancamento>,
}

fn banco<'a>(estado: &'a State<Estado>) -> Result<std::sync::MutexGuard<'a, rusqlite::Connection>, String> {
    estado.db.lock().map_err(|_| "Banco indisponível".to_string())
}

#[tauri::command(rename_all = "snake_case")]
fn analisar_qrcode(
    estado: State<Estado>,
    conteudo: String,
    ignorar_id: Option<i64>,
) -> Result<Analise, String> {
    let chave = chave::extrair(&conteudo)
        .ok_or("Este código não contém uma chave de nota ou cupom fiscal válida.")?;
    let conn = banco(&estado)?;
    let existente = db::buscar_por_chave(&conn, &chave, ignorar_id).map_err(erro_banco)?;
    Ok(Analise {
        cnpj: chave::cnpj(&chave),
        chave,
        existente,
    })
}

/// Lançamento existente com a mesma chave (para avisar sobre cupom repetido).
#[tauri::command(rename_all = "snake_case")]
fn verificar_chave(
    estado: State<Estado>,
    chave: String,
    ignorar_id: Option<i64>,
) -> Result<Option<db::Lancamento>, String> {
    let chave = normalizar_chave(&chave)?;
    let conn = banco(&estado)?;
    db::buscar_por_chave(&conn, &chave, ignorar_id).map_err(erro_banco)
}

#[tauri::command]
async fn buscar_cidade(cnpj: String) -> Result<String, String> {
    cidade::buscar(&cnpj).await
}

#[derive(Deserialize)]
pub struct Dados {
    chave: String,
    data: String,
    cidade: String,
    valor: String,
}

/// Chave opcional: vazia é aceita; se preenchida, precisa ser válida.
fn normalizar_chave(chave: &str) -> Result<String, String> {
    let limpa: String = chave
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_uppercase();
    if limpa.is_empty() || chave::valida(&limpa) {
        Ok(limpa)
    } else {
        Err("Chave NF-e inválida. Confira os 44 caracteres ou deixe o campo vazio.".into())
    }
}

fn normalizar_cidade(cidade: &str) -> Result<String, String> {
    let cidade = cidade.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase();
    if cidade.is_empty() {
        Err("Informe a cidade.".into())
    } else {
        Ok(cidade)
    }
}

struct Validado {
    chave: String,
    data: String,
    cidade: String,
    centavos: i64,
}

fn validar(dados: &Dados) -> Result<Validado, String> {
    if !datas::valida(&dados.data) {
        return Err("Data inválida.".into());
    }
    Ok(Validado {
        chave: normalizar_chave(&dados.chave)?,
        data: dados.data.clone(),
        cidade: normalizar_cidade(&dados.cidade)?,
        centavos: valor::para_centavos(&dados.valor)?,
    })
}

#[tauri::command]
fn criar_lancamento(estado: State<Estado>, dados: Dados) -> Result<db::Lancamento, String> {
    let v = validar(&dados)?;
    let conn = banco(&estado)?;
    db::inserir(&conn, &v.chave, &v.data, &v.cidade, v.centavos).map_err(erro_banco)
}

#[tauri::command]
fn atualizar_lancamento(estado: State<Estado>, id: i64, dados: Dados) -> Result<(), String> {
    let v = validar(&dados)?;
    let conn = banco(&estado)?;
    match db::atualizar(&conn, id, &v.chave, &v.data, &v.cidade, v.centavos).map_err(erro_banco)? {
        0 => Err("Lançamento não encontrado.".into()),
        _ => Ok(()),
    }
}

#[tauri::command]
fn obter_lancamento(estado: State<Estado>, id: i64) -> Result<db::Lancamento, String> {
    let conn = banco(&estado)?;
    db::obter(&conn, id)
        .map_err(erro_banco)?
        .ok_or_else(|| "Lançamento não encontrado.".to_string())
}

#[tauri::command]
fn excluir_lancamento(estado: State<Estado>, id: i64) -> Result<(), String> {
    let conn = banco(&estado)?;
    db::excluir(&conn, id).map_err(erro_banco)?;
    Ok(())
}

fn validar_periodo(inicio: &str, fim: &str) -> Result<(), String> {
    if !datas::valida(inicio) || !datas::valida(fim) {
        return Err("Informe a data inicial e a data final.".into());
    }
    if inicio > fim {
        return Err("A data inicial precisa ser anterior ou igual à data final.".into());
    }
    Ok(())
}

#[tauri::command]
fn resumo_periodo(estado: State<Estado>, inicio: String, fim: String) -> Result<db::Resumo, String> {
    validar_periodo(&inicio, &fim)?;
    let conn = banco(&estado)?;
    db::resumo_periodo(&conn, &inicio, &fim).map_err(erro_banco)
}

#[tauri::command]
fn excluir_periodo(estado: State<Estado>, inicio: String, fim: String) -> Result<usize, String> {
    validar_periodo(&inicio, &fim)?;
    let conn = banco(&estado)?;
    db::excluir_periodo(&conn, &inicio, &fim).map_err(erro_banco)
}

#[tauri::command]
fn arquivar_periodo(estado: State<Estado>, inicio: String, fim: String) -> Result<usize, String> {
    validar_periodo(&inicio, &fim)?;
    let conn = banco(&estado)?;
    db::arquivar_periodo(&conn, &inicio, &fim, true).map_err(erro_banco)
}

#[tauri::command]
fn desarquivar_periodo(estado: State<Estado>, inicio: String, fim: String) -> Result<usize, String> {
    validar_periodo(&inicio, &fim)?;
    let conn = banco(&estado)?;
    db::arquivar_periodo(&conn, &inicio, &fim, false).map_err(erro_banco)
}

#[tauri::command]
fn definir_arquivado(estado: State<Estado>, id: i64, arquivado: bool) -> Result<(), String> {
    let conn = banco(&estado)?;
    db::definir_arquivado(&conn, id, arquivado).map_err(erro_banco)?;
    Ok(())
}

#[tauri::command]
fn listar_arquivados(estado: State<Estado>) -> Result<Vec<db::Lancamento>, String> {
    let conn = banco(&estado)?;
    db::listar(&conn, true).map_err(erro_banco)
}

#[derive(Serialize)]
pub struct Exportacao {
    texto: String,
    quantidade: usize,
    total_centavos: i64,
}

fn gerar_relatorio(
    app: &AppHandle,
    estado: &State<Estado>,
    inicio: &str,
    fim: &str,
) -> Result<Exportacao, String> {
    let (config, itens) = {
        let conn = banco(estado)?;
        let config = Config {
            nome: db::ler_config(&conn, "nome").map_err(erro_banco)?,
            cpf: db::ler_config(&conn, "cpf").map_err(erro_banco)?,
            pix: db::ler_config(&conn, "pix").map_err(erro_banco)?,
            tema: String::new(),
            incluir_chave: incluir_chave(&conn)?,
        };
        let itens = db::pendentes_do_periodo(&conn, inicio, fim).map_err(erro_banco)?;
        (config, itens)
    };
    if config.nome.is_empty() || config.cpf.is_empty() || config.pix.is_empty() {
        return Err("Preencha nome, CPF e chave Pix nas Configurações antes de exportar.".into());
    }
    if itens.is_empty() {
        return Err("Nenhum lançamento pendente nesse período.".into());
    }
    let linhas: Vec<relatorio::Linha> = itens
        .iter()
        .map(|l| relatorio::Linha {
            data: &l.data,
            cidade: &l.cidade,
            valor_centavos: l.valor_centavos,
            chave: if config.incluir_chave { &l.chave } else { "" },
        })
        .collect();
    let texto = relatorio::montar(&config.nome, &config.cpf, &config.pix, inicio, fim, &linhas);
    app.clipboard()
        .write_text(texto.clone())
        .map_err(|e| format!("Não foi possível copiar para a área de transferência: {e}"))?;
    Ok(Exportacao {
        quantidade: itens.len(),
        total_centavos: itens.iter().map(|l| l.valor_centavos).sum(),
        texto,
    })
}

/// Monta o relatório dos pendentes do período e copia para a área de transferência.
#[tauri::command]
fn exportar(
    app: AppHandle,
    estado: State<Estado>,
    inicio: String,
    fim: String,
) -> Result<Exportacao, String> {
    validar_periodo(&inicio, &fim)?;
    gerar_relatorio(&app, &estado, &inicio, &fim)
}

/// Exporta todos os pendentes: período do mais antigo ao mais recente.
#[tauri::command]
fn exportar_tudo(app: AppHandle, estado: State<Estado>) -> Result<Exportacao, String> {
    let intervalo = {
        let conn = banco(&estado)?;
        db::intervalo_pendentes(&conn).map_err(erro_banco)?
    };
    let (inicio, fim) = intervalo.ok_or_else(|| "Nenhum lançamento pendente para exportar.".to_string())?;
    gerar_relatorio(&app, &estado, &inicio, &fim)
}

/// Desfaz uma exclusão: recoloca o lançamento como estava.
#[tauri::command]
fn restaurar_lancamento(estado: State<Estado>, lancamento: db::Lancamento) -> Result<(), String> {
    let conn = banco(&estado)?;
    db::restaurar(&conn, &lancamento).map_err(erro_banco)
}

#[tauri::command]
fn listar_pendentes(estado: State<Estado>) -> Result<Vec<db::Lancamento>, String> {
    let conn = banco(&estado)?;
    db::listar(&conn, false).map_err(erro_banco)
}

fn itens_atuais(conn: &rusqlite::Connection) -> Result<Vec<backup::Item>, String> {
    let mut todos = db::listar(conn, false).map_err(erro_banco)?;
    todos.extend(db::listar(conn, true).map_err(erro_banco)?);
    Ok(todos
        .into_iter()
        .map(|l| backup::Item {
            data: l.data,
            cidade: l.cidade,
            valor_centavos: l.valor_centavos,
            chave: l.chave,
            arquivado: l.arquivado,
        })
        .collect())
}

/// Texto do backup com todos os lançamentos.
#[tauri::command(rename_all = "snake_case")]
fn gerar_backup(estado: State<Estado>, gerado_em: String) -> Result<String, String> {
    let itens = itens_atuais(&*banco(&estado)?)?;
    if itens.is_empty() {
        return Err("Nenhum lançamento para guardar no backup.".into());
    }
    backup::gerar(itens, &gerado_em)
}

#[derive(Serialize)]
pub struct ResumoBackup {
    pendentes: usize,
    arquivados: usize,
    total_centavos: i64,
    /// Lançamentos que já estão no app.
    no_app: usize,
    /// Lançamentos do backup que faltam no app.
    novos: usize,
}

/// Confere o arquivo escolhido, sem gravar nada.
#[tauri::command]
fn analisar_backup(estado: State<Estado>, texto: String) -> Result<ResumoBackup, String> {
    let itens = backup::ler(&texto)?;
    let atuais = itens_atuais(&*banco(&estado)?)?;
    let arquivados = itens.iter().filter(|i| i.arquivado).count();
    Ok(ResumoBackup {
        pendentes: itens.len() - arquivados,
        arquivados,
        total_centavos: itens.iter().map(|i| i.valor_centavos).sum(),
        no_app: atuais.len(),
        novos: backup::faltantes(&atuais, itens).len(),
    })
}

/// Importa o backup e devolve quantos lançamentos entraram.
/// Ao substituir, guarda antes uma cópia dos dados atuais na pasta interna do app.
#[tauri::command]
fn importar_backup(
    app: AppHandle,
    estado: State<Estado>,
    texto: String,
    substituir: bool,
) -> Result<usize, String> {
    let itens = backup::ler(&texto)?;
    let mut conn = banco(&estado)?;
    let atuais = itens_atuais(&conn)?;
    let itens = if substituir {
        if !atuais.is_empty() {
            let copia = backup::gerar(atuais, "")?;
            app.path()
                .app_data_dir()
                .map_err(|e| e.to_string())
                .and_then(|p| {
                    std::fs::write(p.join("antes-da-importacao.json"), copia).map_err(|e| e.to_string())
                })
                .map_err(|_| "Nada foi importado: sem espaço para guardar os dados atuais.".to_string())?;
        }
        itens
    } else {
        backup::faltantes(&atuais, itens)
    };
    db::importar(&mut conn, &itens, substituir).map_err(erro_banco)?;
    Ok(itens.len())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let construtor =
        tauri::Builder::default().plugin(tauri_plugin_clipboard_manager::init());
    #[cfg(mobile)]
    let construtor = construtor
        .plugin(tauri_plugin_barcode_scanner::init())
        .plugin(tauri_plugin_arquivos::init());

    construtor
        .setup(|app| {
            let pasta = app.path().app_data_dir()?;
            std::fs::create_dir_all(&pasta)?;
            let conn = db::abrir(&pasta.join("rid.db"))?;
            app.manage(Estado {
                db: Mutex::new(conn),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            obter_config,
            salvar_config,
            salvar_tema,
            salvar_incluir_chave,
            analisar_qrcode,
            verificar_chave,
            buscar_cidade,
            criar_lancamento,
            atualizar_lancamento,
            obter_lancamento,
            excluir_lancamento,
            resumo_periodo,
            excluir_periodo,
            arquivar_periodo,
            desarquivar_periodo,
            definir_arquivado,
            listar_arquivados,
            exportar,
            exportar_tudo,
            restaurar_lancamento,
            listar_pendentes,
            gerar_backup,
            analisar_backup,
            importar_backup
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o RID");
}
