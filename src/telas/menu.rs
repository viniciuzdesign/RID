use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::api::{self, Config};
use crate::app::Tela;
use crate::dialogo::{self, Dialogos, Opcao};
use crate::telas::periodo::Acao;
use crate::util::moeda;

fn opcao(tela: RwSignal<Tela>, destino: Tela, titulo: &'static str, detalhe: &'static str) -> impl IntoView {
    view! {
        <li>
            <button class="opcao" on:click=move |_| tela.set(destino)>
                <strong>{titulo}</strong>
                <span>{detalhe}</span>
            </button>
        </li>
    }
}

fn botao_acao(
    titulo: &'static str,
    detalhe: &'static str,
    ocupado: RwSignal<bool>,
    acao: impl Fn() + 'static,
) -> impl IntoView {
    view! {
        <li>
            <button class="opcao" disabled=move || ocupado.get() on:click=move |_| acao()>
                <strong>{titulo}</strong>
                <span>{detalhe}</span>
            </button>
        </li>
    }
}

fn gravar_backup(
    texto: String,
    substituir: bool,
    tela: RwSignal<Tela>,
    aviso: RwSignal<Option<String>>,
    dialogos: Dialogos,
) {
    spawn_local(async move {
        match api::importar_backup(texto, substituir).await {
            Ok(n) => {
                aviso.set(Some(format!("Backup importado: {n} lançamento(s).")));
                tela.set(Tela::Pendentes);
            }
            Err(e) => dialogos.avisar(e),
        }
    });
}

#[component]
pub fn Menu(
    tela: RwSignal<Tela>,
    aviso: RwSignal<Option<String>>,
    config: RwSignal<Config>,
) -> impl IntoView {
    let dialogos = dialogo::usar();
    let ocupado = RwSignal::new(false);
    let incluir = move || config.with(|c| c.incluir_chave);

    let alternar_chave = move |_| {
        let ativo = !config.with_untracked(|c| c.incluir_chave);
        config.update(|c| c.incluir_chave = ativo);
        spawn_local(async move {
            if let Err(e) = api::salvar_incluir_chave(ativo).await {
                config.update(|c| c.incluir_chave = !ativo);
                dialogos.avisar(e);
            }
        });
    };

    let exportar = move || {
        ocupado.set(true);
        spawn_local(async move {
            let resultado = api::exportar_backup().await;
            ocupado.try_set(false);
            if let Err(e) = resultado {
                dialogos.avisar(e);
            }
        });
    };

    // App vazio: o backup entra direto. Com lançamentos: mesclar ou substituir.
    let importar = move || {
        ocupado.set(true);
        spawn_local(async move {
            let resultado = async {
                let Some(texto) = api::escolher_arquivo().await? else {
                    return Ok(None);
                };
                let resumo = api::analisar_backup(texto.clone()).await?;
                Ok::<_, String>(Some((texto, resumo)))
            }
            .await;
            ocupado.try_set(false);
            let (texto, r) = match resultado {
                Ok(Some(lido)) => lido,
                Ok(None) => return,
                Err(e) => return dialogos.avisar(e),
            };
            if r.no_app == 0 {
                return gravar_backup(texto, false, tela, aviso, dialogos);
            }
            let mensagem = format!(
                "O backup tem {} pendente(s) e {} arquivado(s), somando {}. O app já tem {} lançamento(s).\n\nMesclar: mantém o que está no app e acrescenta o que falta ({} lançamento(s)).\n\nSubstituir tudo: apaga os lançamentos do app e deixa só os do backup.",
                r.pendentes,
                r.arquivados,
                moeda(r.total_centavos),
                r.no_app,
                r.novos,
            );
            let copia = texto.clone();
            dialogos.escolher(
                mensagem,
                vec![
                    Opcao::nova("Mesclar", false, move || {
                        gravar_backup(copia.clone(), false, tela, aviso, dialogos)
                    }),
                    Opcao::nova("Substituir tudo", true, move || {
                        gravar_backup(texto.clone(), true, tela, aviso, dialogos)
                    }),
                ],
            );
        });
    };

    view! {
        <main class="conteudo">
            <h2>"Opções"</h2>
            <ul class="lista opcoes">
                {opcao(
                    tela,
                    Tela::Periodo(Acao::Exportar),
                    "Exportar relatório",
                    "Copia o texto para colar onde quiser.",
                )}
                <li>
                    <button
                        class="opcao com-chave"
                        role="switch"
                        aria-checked=move || incluir().to_string()
                        on:click=alternar_chave
                    >
                        <strong>"Incluir chave NF-e na exportação"</strong>
                        <span>"Mostra a chave abaixo de cada cupom no relatório"</span>
                        <i class="interruptor" aria-hidden="true"></i>
                    </button>
                </li>
                {opcao(
                    tela,
                    Tela::Periodo(Acao::Arquivar),
                    "Arquivar por período",
                    "Tira da tela inicial o que já foi reembolsado",
                )}
                {opcao(tela, Tela::Arquivados, "Ver arquivados", "Consultar, editar ou desarquivar")}
            </ul>
            <h3 class="titulo-grupo">"Backup"</h3>
            <ul class="lista opcoes">
                {botao_acao(
                    "Exportar backup completo",
                    "Salva no Google Drive todos os lançamentos, pendentes e arquivados",
                    ocupado,
                    exportar,
                )}
                {botao_acao(
                    "Importar backup",
                    "Traz de volta os lançamentos de um arquivo de backup",
                    ocupado,
                    importar,
                )}
            </ul>
            <h3 class="titulo-grupo">"Geral"</h3>
            <ul class="lista opcoes">
                {opcao(
                    tela,
                    Tela::Configuracoes,
                    "Configurações",
                    "Nome, CPF, chave Pix e aparência",
                )}
                {opcao(
                    tela,
                    Tela::Periodo(Acao::Excluir),
                    "Excluir por período",
                    "Apaga lançamentos de vez, pendentes e arquivados",
                )}
            </ul>
            <button class="botao secundario" on:click=move |_| tela.set(Tela::Pendentes)>
                "Voltar"
            </button>
        </main>
    }
}
