//! Backup completo em JSON: todos os lançamentos, separados em pendentes e arquivados.

use crate::{chave, datas, valor};
use serde::{Deserialize, Serialize};

const APP: &str = "RID";
const FORMATO: u32 = 1;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Item {
    pub data: String,
    pub cidade: String,
    pub valor_centavos: i64,
    #[serde(default)]
    pub chave: String,
    /// Não vai no arquivo: é dado pelo grupo em que o item está.
    #[serde(skip)]
    pub arquivado: bool,
}

#[derive(Serialize, Deserialize)]
struct Arquivo {
    app: String,
    formato: u32,
    #[serde(default)]
    gerado_em: String,
    pendentes: Vec<Item>,
    arquivados: Vec<Item>,
}

/// Monta o texto do arquivo. `gerado_em` é "AAAA-MM-DD HH:MM" no fuso do celular.
pub fn gerar(itens: Vec<Item>, gerado_em: &str) -> Result<String, String> {
    let (arquivados, pendentes) = itens.into_iter().partition(|i| i.arquivado);
    serde_json::to_string_pretty(&Arquivo {
        app: APP.into(),
        formato: FORMATO,
        gerado_em: gerado_em.into(),
        pendentes,
        arquivados,
    })
    .map_err(|e| format!("Não foi possível montar o backup: {e}"))
}

/// Lê e confere o arquivo inteiro: se um item for inválido, nada é aceito.
pub fn ler(texto: &str) -> Result<Vec<Item>, String> {
    let json: serde_json::Value = serde_json::from_str(texto.trim_start_matches('\u{feff}'))
        .map_err(|_| "Este arquivo não é um backup do RID.".to_string())?;
    if json["app"].as_str() != Some(APP) {
        return Err("Este arquivo não é um backup do RID.".into());
    }
    if json["formato"].as_u64().is_some_and(|f| f > u64::from(FORMATO)) {
        return Err("Este backup é de uma versão mais nova do RID. Atualize o app.".into());
    }
    let danificado = || "Este backup está danificado. Nada foi importado.".to_string();
    let arquivo: Arquivo = serde_json::from_value(json).map_err(|_| danificado())?;
    let mut itens = arquivo.pendentes;
    itens.extend(arquivo.arquivados.into_iter().map(|i| Item { arquivado: true, ..i }));
    for i in &mut itens {
        i.cidade = i.cidade.split_whitespace().collect::<Vec<_>>().join(" ").to_uppercase();
        let valido = datas::valida(&i.data)
            && !i.cidade.is_empty()
            && (1..=valor::MAXIMO_CENTAVOS).contains(&i.valor_centavos)
            && (i.chave.is_empty() || chave::valida(&i.chave));
        if !valido {
            return Err(danificado());
        }
    }
    if itens.is_empty() {
        return Err("Este backup não tem nenhum lançamento.".into());
    }
    Ok(itens)
}

/// Itens do backup que ainda não estão no app. O que já existe no app não muda.
/// Cada lançamento do app corresponde a no máximo um do backup, então cupons lançados
/// duas vezes de propósito continuam dois.
pub fn faltantes(atuais: &[Item], backup: Vec<Item>) -> Vec<Item> {
    let mut livres: Vec<&Item> = atuais.iter().collect();
    let mut casar = |igual: &dyn Fn(&Item) -> bool| match livres.iter().position(|a| igual(a)) {
        Some(p) => {
            livres.swap_remove(p);
            true
        }
        None => false,
    };
    // Primeiro os idênticos; depois os de mesma chave (editados desde o backup).
    let mut resto: Vec<Item> = Vec::new();
    for b in backup {
        let identico = |a: &Item| {
            a.data == b.data
                && a.cidade == b.cidade
                && a.valor_centavos == b.valor_centavos
                && a.chave == b.chave
        };
        if !casar(&identico) {
            resto.push(b);
        }
    }
    resto.retain(|b| b.chave.is_empty() || !casar(&|a: &Item| a.chave == b.chave));
    resto
}

#[cfg(test)]
mod testes {
    use super::*;

    fn item(data: &str, valor_centavos: i64, arquivado: bool) -> Item {
        Item { data: data.into(), cidade: "SÃO PAULO".into(), valor_centavos, chave: String::new(), arquivado }
    }

    fn com_chave(valor_centavos: i64) -> Item {
        let base = "3526110123456700019065001000012345100012345";
        Item {
            chave: format!("{base}{}", chave::digito_verificador(base)),
            ..item("2026-11-03", valor_centavos, false)
        }
    }

    #[test]
    fn vai_e_volta_separado_por_grupo() {
        let itens = vec![com_chave(3250), item("2026-11-04", 2800, false), item("2026-10-01", 100, true)];
        let texto = gerar(itens.clone(), "2027-01-01 19:46").unwrap();
        let json: serde_json::Value = serde_json::from_str(&texto).unwrap();
        assert_eq!(json["pendentes"].as_array().unwrap().len(), 2);
        assert_eq!(json["arquivados"].as_array().unwrap().len(), 1);
        assert_eq!(ler(&texto).unwrap(), itens);
        assert_eq!(ler(&format!("\u{feff}{texto}")).unwrap(), itens);
    }

    #[test]
    fn recusa_arquivos_errados() {
        let bom = gerar(vec![item("2026-11-04", 2800, false)], "").unwrap();
        for ruim in [
            String::new(),
            "foto".into(),
            "[1]".into(),
            "{}".into(),
            bom[..bom.len() / 2].to_string(),
            bom.replace("\"RID\"", "\"treino\""),
            bom.replace("\"formato\": 1", "\"formato\": 2"),
            bom.replace("2026-11-04", "2026-13-04"),
            bom.replace("2800", "0"),
            bom.replace("2800", "-5"),
            bom.replace("\"chave\": \"\"", "\"chave\": \"123\""),
            bom.replace("SÃO PAULO", " "),
            gerar(vec![], "").unwrap(),
        ] {
            assert!(ler(&ruim).is_err(), "deveria recusar: {ruim}");
        }
    }

    #[test]
    fn mesclar_so_acrescenta_o_que_falta() {
        let a = item("2026-11-04", 2800, false);
        let b = item("2026-11-05", 1000, true);
        assert_eq!(faltantes(&[a.clone()], vec![a.clone(), b.clone()]), vec![b.clone()]);
        // Arquivado no app depois do backup: não duplica.
        assert!(faltantes(&[Item { arquivado: true, ..a.clone() }], vec![a.clone()]).is_empty());
        // Mesma chave com valor corrigido no app: fica o do app.
        assert!(faltantes(&[com_chave(4000)], vec![com_chave(3250)]).is_empty());
        // Cupom repetido de propósito no backup: falta um.
        assert_eq!(faltantes(&[com_chave(3250)], vec![com_chave(3250), com_chave(3250)]).len(), 1);
        assert_eq!(faltantes(&[a.clone()], vec![a.clone(), a.clone()]).len(), 1);
        assert_eq!(faltantes(&[], vec![a, b]).len(), 2);
    }
}
