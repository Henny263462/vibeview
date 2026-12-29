use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;
use serde_json::{Value, json};
use std::time::Duration;
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use vibeview_lang::{t, tf};

pub const CLOUD: &str = "https://app.documenso.com";
const LARGEST: u64 = 1 << 30;

#[derive(Clone)]
pub struct Door {
    pub home: String,
    pub token: String,
}

#[derive(Clone, Debug)]
pub struct Person {
    pub name: String,
    pub email: String,
    pub signs: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Sign,
    Date,
    Name,
}

#[derive(Clone, Debug)]
pub struct Spot {
    pub person: usize,
    pub kind: Kind,
    pub page: usize,
    pub part: [f32; 4],
}

pub struct Letter {
    pub title: String,
    pub people: Vec<Person>,
    pub spots: Vec<Spot>,
    pub in_turn: bool,
    pub remind: Option<u32>,
    pub message: String,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "UPPERCASE")]
pub enum State {
    Draft,
    Pending,
    Completed,
    Rejected,
    Cancelled,
    #[default]
    #[serde(other)]
    Other,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Signer {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub role: String,
    pub token: String,
    pub signing_status: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Sent {
    pub id: String,
    pub title: String,
    pub status: State,
    pub created_at: String,
    pub recipients: Vec<Signer>,
}

#[derive(Deserialize)]
struct Listed {
    data: Vec<Sent>,
}

impl Signer {
    pub fn is_open(&self) -> bool {
        self.role != "CC" && self.signing_status == "NOT_SIGNED"
    }
}

impl Person {
    pub fn is_whole(&self) -> bool {
        let good = |(user, host): (&str, &str)| !user.is_empty() && host.contains('.') && !host.starts_with('.') && !host.ends_with('.');
        !self.name.is_empty() && !self.email.contains(char::is_whitespace) && self.email.split_once('@').is_some_and(good)
    }
}

pub fn address(typed: &str) -> Result<String> {
    let typed = typed.trim().trim_end_matches('/').trim_end_matches("/api/v2").trim_end_matches('/');
    let home = if typed.contains("://") { typed.to_string() } else { format!("https://{typed}") };
    let host = host(&home);
    let near = ["localhost", "127.0.0.1"].contains(&host.split(':').next().unwrap_or_default());
    let safe = home.starts_with("https://") || home.starts_with("http://") && near;
    if typed.is_empty() || host.is_empty() || host.ends_with(':') || !safe || home.contains([' ', '?', '#', '@']) {
        bail!(t("Enter the address of the service, it has to start with https://"));
    }
    Ok(home)
}

pub fn host(home: &str) -> &str {
    home.split("://").last().unwrap_or(home).split('/').next().unwrap_or_default()
}

fn payload(letter: &Letter) -> Value {
    let fields = |person: usize| -> Vec<Value> {
        let own = letter.spots.iter().filter(|spot| spot.person == person);
        own.map(|spot| {
            let kind = match spot.kind {
                Kind::Sign => "SIGNATURE",
                Kind::Date => "DATE",
                Kind::Name => "NAME",
            };
            let [x, y, wide, high] = spot.part.map(|part| (part as f64 * 1000.).round() / 1000.);
            json!({ "identifier": 0, "type": kind, "page": spot.page + 1, "positionX": x, "positionY": y, "width": wide, "height": high })
        })
        .collect()
    };
    let people = letter.people.iter().enumerate().map(|(index, person)| {
        let role = if person.signs { "SIGNER" } else { "CC" };
        let mut out = json!({ "name": person.name, "email": person.email, "role": role, "fields": fields(index) });
        if letter.in_turn {
            out["signingOrder"] = json!(index + 1);
        }
        out
    });
    let german = vibeview_lang::code() == "de";
    let mut meta = json!({
        "distributionMethod": "EMAIL",
        "signingOrder": if letter.in_turn { "SEQUENTIAL" } else { "PARALLEL" },
        "language": if german { "de" } else { "en" },
        "dateFormat": if german { "dd.MM.yyyy" } else { "yyyy-MM-dd" },
    });
    if !letter.message.is_empty() {
        meta["message"] = json!(letter.message);
    }
    if let Some(zone) = jiff::tz::TimeZone::system().iana_name() {
        meta["timezone"] = json!(zone);
    }
    if let Some(days) = letter.remind {
        let every = json!({ "unit": "day", "amount": days });
        meta["reminderSettings"] = json!({ "sendAfter": every, "repeatEvery": every });
    }
    json!({ "type": "DOCUMENT", "title": letter.title, "recipients": people.collect::<Vec<_>>(), "meta": meta })
}

fn parcel(border: &str, payload: &Value, pdf: &[u8]) -> Vec<u8> {
    let head = format!(
        "--{border}\r\nContent-Disposition: form-data; name=\"payload\"\r\n\r\n{payload}\r\n--{border}\r\n\
         Content-Disposition: form-data; name=\"files\"; filename=\"document.pdf\"\r\nContent-Type: application/pdf\r\n\r\n"
    );
    [head.as_bytes(), pdf, format!("\r\n--{border}--\r\n").as_bytes()].concat()
}

impl Door {
    fn agent(&self) -> Agent {
        let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
        Agent::config_builder()
            .https_only(self.home.starts_with("https://"))
            .tls_config(tls)
            .user_agent("VibeView")
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_send_body(Some(Duration::from_secs(600)))
            .timeout_recv_response(Some(Duration::from_secs(120)))
            .timeout_recv_body(Some(Duration::from_secs(600)))
            .build()
            .into()
    }

    fn call(&self, path: &str, body: Option<(&str, Vec<u8>)>) -> Result<Vec<u8>> {
        let url = format!("{}/api/v2/{path}", self.home);
        let answer = match body {
            Some((kind, body)) => self.agent().post(&url).header("Authorization", &self.token).header("Content-Type", kind).send(body),
            None => self.agent().get(&url).header("Authorization", &self.token).call(),
        };
        let mut answer = answer.with_context(|| tf("{} cannot be reached", &[&host(&self.home)]))?;
        let status = answer.status().as_u16();
        let data = answer.body_mut().with_config().limit(LARGEST).read_to_vec()?;
        if (200..300).contains(&status) {
            return Ok(data);
        }
        let said = serde_json::from_slice::<Value>(&data).ok().and_then(|said| Some(said["message"].as_str()?.to_string()));
        Err(match status {
            401 | 403 => anyhow!(t("The service does not accept this API key")),
            429 => anyhow!(t("The service accepts no more requests right now. Try again later.")),
            _ => anyhow!(tf("The service answers: {}", &[&said.unwrap_or_else(|| status.to_string())])),
        })
    }

    fn tell(&self, path: &str, body: &Value) -> Result<Vec<u8>> {
        self.call(path, Some(("application/json", serde_json::to_vec(body)?)))
    }

    pub fn list(&self) -> Result<Vec<Sent>> {
        let data = self.call("envelope?type=DOCUMENT&page=1&perPage=50&orderByColumn=createdAt&orderByDirection=desc", None)?;
        let listed: Listed = serde_json::from_slice(&data).context(t("The service answers in a way VibeView does not know"))?;
        Ok(listed.data)
    }

    pub fn send(&self, letter: &Letter, pdf: &[u8]) -> Result<()> {
        let border = format!("VibeView{}", vibeview_core::fresh());
        let body = parcel(&border, &payload(letter), pdf);
        let made = self.call("envelope/create", Some((&format!("multipart/form-data; boundary={border}"), body)))?;
        let made: Value = serde_json::from_slice(&made)?;
        let id = made["id"].as_str().context(t("The service answers in a way VibeView does not know"))?;
        let sent = self.tell("envelope/distribute", &json!({ "envelopeId": id }));
        if sent.is_err() {
            let _ = self.tell("envelope/delete", &json!({ "envelopeId": id }));
        }
        sent.map(drop)
    }

    pub fn remind(&self, sent: &Sent) -> Result<()> {
        let open: Vec<i64> = sent.recipients.iter().filter(|signer| signer.is_open()).map(|signer| signer.id).collect();
        self.tell("envelope/redistribute", &json!({ "envelopeId": sent.id, "recipients": open })).map(drop)
    }

    pub fn withdraw(&self, id: &str) -> Result<()> {
        self.tell("envelope/cancel", &json!({ "envelopeId": id })).map(drop)
    }

    pub fn fetch(&self, id: &str) -> Result<Vec<u8>> {
        let whole: Value = serde_json::from_slice(&self.call(&format!("envelope/{id}"), None)?)?;
        let item = whole["envelopeItems"][0]["id"].as_str().context(t("The service answers in a way VibeView does not know"))?;
        self.call(&format!("envelope/item/{item}/download?version=signed"), None)
    }

    pub fn link(&self, signer: &Signer) -> String {
        format!("{}/sign/{}", self.home, signer.token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_safe_addresses() {
        assert_eq!(address(" sign.example.org/ ").unwrap(), "https://sign.example.org");
        assert_eq!(address("https://sign.example.org/api/v2/").unwrap(), "https://sign.example.org");
        assert_eq!(address("http://localhost:3000").unwrap(), "http://localhost:3000");
        for bad in ["", "http://sign.example.org", "https://", "http://localhost@evil.example", "ftp://x.example", "http://localhost.evil.example"] {
            assert!(address(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn knows_whole_people() {
        let person = |name: &str, email: &str| Person { name: name.into(), email: email.into(), signs: true };
        assert!(person("Erika", "erika@example.org").is_whole());
        for (name, email) in [("", "erika@example.org"), ("Erika", "erika"), ("Erika", "erika@org"), ("Erika", "er ika@example.org")] {
            assert!(!person(name, email).is_whole(), "{email}");
        }
    }
    #[test]
    fn loads_the_signed_file() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let home = format!("http://{}", server.local_addr().unwrap());
        let answers = std::thread::spawn(move || {
            let answer = |body: &str| {
                let (mut line, mut asked) = (server.accept().unwrap().0, [0; 2048]);
                let size = line.read(&mut asked).unwrap();
                write!(line, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
                String::from_utf8_lossy(&asked[..size]).into_owned()
            };
            [answer(r#"{"envelopeItems":[{"id":"item_7"}]}"#), answer("%PDF-1.7")]
        });
        assert_eq!(Door { home, token: "api_x".into() }.fetch("envelope_1").unwrap(), b"%PDF-1.7");
        let [first, second] = answers.join().unwrap();
        assert!(first.starts_with("GET /api/v2/envelope/envelope_1 ") && first.contains("api_x"));
        assert!(second.starts_with("GET /api/v2/envelope/item/item_7/download?version=signed "));
    }
}
