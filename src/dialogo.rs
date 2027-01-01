//! Diálogos de aviso ("OK") e de confirmação, desenhados pela própria página.

use leptos::prelude::*;
use std::sync::Arc;

type Acao = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub struct Opcao {
    rotulo: String,
    perigo: bool,
    acao: Acao,
}

impl Opcao {
    pub fn nova(rotulo: impl Into<String>, perigo: bool, acao: impl Fn() + Send + Sync + 'static) -> Self {
        Opcao { rotulo: rotulo.into(), perigo, acao: Arc::new(acao) }
    }
}

#[derive(Clone)]
struct Dialogo {
    mensagem: String,
    opcoes: Vec<Opcao>,
}

#[derive(Clone, Copy)]
pub struct Dialogos(RwSignal<Option<Dialogo>>);

impl Dialogos {
    pub fn novo() -> Self {
        Dialogos(RwSignal::new(None))
    }

    /// Mensagem com um único botão "OK".
    pub fn avisar(&self, mensagem: impl Into<String>) {
        self.0.try_set(Some(Dialogo {
            mensagem: mensagem.into(),
            opcoes: Vec::new(),
        }));
    }

    /// Mensagem com "Cancelar" e um botão de confirmação que executa `acao`.
    pub fn confirmar(
        &self,
        mensagem: impl Into<String>,
        rotulo: impl Into<String>,
        acao: impl Fn() + Send + Sync + 'static,
    ) {
        let rotulo = rotulo.into();
        let perigo = rotulo.starts_with("Excluir");
        self.escolher(mensagem, vec![Opcao::nova(rotulo, perigo, acao)]);
    }

    /// Mensagem com "Cancelar" e uma ou mais opções. Com duas ou mais, os botões ficam empilhados.
    pub fn escolher(&self, mensagem: impl Into<String>, opcoes: Vec<Opcao>) {
        self.0.try_set(Some(Dialogo {
            mensagem: mensagem.into(),
            opcoes,
        }));
    }

    fn fechar(&self) {
        self.0.try_set(None);
    }
}

pub fn usar() -> Dialogos {
    expect_context::<Dialogos>()
}

#[component]
pub fn CamadaDialogos() -> impl IntoView {
    let dialogos = usar();
    move || {
        dialogos.0.get().map(|d| {
            let empilhar = d.opcoes.len() > 1;
            let rotulo_fechar = if d.opcoes.is_empty() { "OK" } else { "Cancelar" };
            let classe_fechar = if d.opcoes.is_empty() { "botao" } else { "botao secundario" };
            let fechar = view! {
                <button class=classe_fechar on:click=move |_| dialogos.fechar()>
                    {rotulo_fechar}
                </button>
            };
            let opcoes = d
                .opcoes
                .into_iter()
                .map(|o| {
                    let classe = if o.perigo { "botao perigo" } else { "botao" };
                    view! {
                        <button
                            class=classe
                            on:click=move |_| {
                                dialogos.fechar();
                                (o.acao)();
                            }
                        >
                            {o.rotulo}
                        </button>
                    }
                })
                .collect_view();
            view! {
                <div class="fundo-dialogo">
                    <div class="dialogo" role="dialog">
                        <p>{d.mensagem}</p>
                        <div class="acoes-dialogo" class:empilhadas=empilhar>{fechar}{opcoes}</div>
                    </div>
                </div>
            }
        })
    }
}
