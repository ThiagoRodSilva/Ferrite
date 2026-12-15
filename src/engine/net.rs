//! Cliente de rede mínimo: GET e envio de formulário.

use std::time::Duration;

use ureq::{Agent, AgentBuilder};

use crate::engine::dom::FormSubmit;

/// Agente se identificando: alguns sites barram o User-Agent do `ureq`.
pub const USER_AGENT: &str = "FerriteEngine/0.1";
const CONNECT_TIMEOUT: Duration = Duration::from_secs(6);
const READ_TIMEOUT: Duration = Duration::from_secs(12);

pub struct NetworkClient {
    agent: Agent,
}

impl NetworkClient {
    /// Cliente com o conector TLS do sistema.
    ///
    /// No Windows é a SChannel, o mesmo trust store da WebView2 — e nenhum
    /// código C compilado, ao contrário do `rustls` + `ring`.
    pub fn new() -> Result<Self, String> {
        let connector = ureq::native_tls::TlsConnector::new()
            .map_err(|err| format!("falha ao criar o conector TLS: {err}"))?;

        Ok(Self {
            agent: AgentBuilder::new()
                .timeout_connect(CONNECT_TIMEOUT)
                .timeout_read(READ_TIMEOUT)
                .user_agent(USER_AGENT)
                .tls_connector(std::sync::Arc::new(connector))
                .build(),
        })
    }

    /// URL final (depois dos redirecionamentos) e o corpo da resposta.
    pub fn fetch_get(&self, url: &str) -> Result<(String, String), String> {
        read_response(self.agent.get(url).call())
    }

    /// Envia o formulário; `action` já é absoluta.
    pub fn submit_form(&self, form: &FormSubmit) -> Result<(String, String), String> {
        let fields: Vec<(&str, &str)> = form
            .pairs()
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect();

        let request = if form.method.eq_ignore_ascii_case("post") {
            self.agent.post(&form.action).send_form(&fields)
        } else {
            self.agent.get(&form.action).query_pairs(fields).call()
        };

        read_response(request)
    }
}

/// Corpo como texto; falhas de transporte e de status viram mensagem.
fn read_response(
    response: Result<ureq::Response, ureq::Error>,
) -> Result<(String, String), String> {
    match response {
        Ok(response) => {
            let url = response.get_url().to_string();
            let body = response
                .into_string()
                .map_err(|err| format!("falha ao ler a resposta: {err}"))?;
            Ok((url, body))
        }
        Err(ureq::Error::Status(code, response)) => {
            let detail = body_detail(response);
            Err(format!("o servidor respondeu {code}{detail}"))
        }
        Err(ureq::Error::Transport(err)) => Err(err.to_string()),
    }
}

/// Primeira linha útil do corpo do erro, para a mensagem não ficar só o código.
fn body_detail(response: ureq::Response) -> String {
    let text = response.into_string().unwrap_or_default();
    let detail: String = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default()
        .trim()
        .chars()
        .take(120)
        .collect();
    if detail.is_empty() {
        String::new()
    } else {
        format!(": {detail}")
    }
}
