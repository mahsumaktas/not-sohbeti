//! Yapay zekâ: yerel (Apple Intelligence: fm-rs ile süreç içinde, Ollama, LM Studio) ve bulut (OpenAI, Anthropic).
//! Ağ isteğini `ag.rs` yapar (Rust, sistem TLS'i); anahtar yalnız istek başlığında bellekte durur.
//! Anahtarlar macOS Anahtar Zinciri'nde durur. Yapay zekâ kapalıyken bu modülden hiçbir şey çalışmaz.

use crate::ag::{self, Istek};
use fm_rs::{GenerationOptions, ModelAvailability, Session, SystemLanguageModel};
use security_framework::passwords;
use std::{fmt, path::Path, time::Duration};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Saglayici {
    Apple,
    Ollama,
    LmStudio,
    OpenAi,
    Anthropic,
}

use Saglayici::*;

impl Saglayici {
    pub const YEREL: [Self; 3] = [Apple, Ollama, LmStudio];
    pub const BULUT: [Self; 2] = [OpenAi, Anthropic];

    pub fn ad(self) -> &'static str {
        match self {
            Apple => "Apple Intelligence",
            Ollama => "Ollama",
            LmStudio => "LM Studio",
            OpenAi => "OpenAI",
            Anthropic => "Anthropic (Claude)",
        }
    }

    pub fn kisa(self) -> &'static str {
        match self {
            Apple => "apple",
            Ollama => "ollama",
            LmStudio => "lmstudio",
            OpenAi => "openai",
            Anthropic => "anthropic",
        }
    }

    pub fn bul(s: &str) -> Option<Self> {
        Self::YEREL.into_iter().chain(Self::BULUT).find(|x| x.kisa() == s)
    }

    pub fn yerel(self) -> bool {
        Self::YEREL.contains(&self)
    }

    fn kok(self) -> &'static str {
        match self {
            Apple => "",
            Ollama => "http://localhost:11434/v1",
            LmStudio => "http://localhost:1234/v1",
            OpenAi => "https://api.openai.com/v1",
            Anthropic => "https://api.anthropic.com/v1",
        }
    }

    pub fn adres(self) -> &'static str {
        match self {
            Ollama => "localhost:11434",
            LmStudio => "localhost:1234",
            Apple => "macOS · cihazda",
            _ => "",
        }
    }
}

impl fmt::Display for Saglayici {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.ad())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub ad: String,
    pub not: String,
}

// ---------------------------------------------------------------- JSON (GPUI'nin getirdiği serde_json)

pub use serde_json::Value as Json;

/// Metnin içindeki ilk `{` ile son `}` arasını çözer: modeller JSON'u açıklamayla sarabiliyor.
pub fn json_icinden(s: &str) -> Option<Json> {
    serde_json::from_str(s.get(s.find('{')?..=s.rfind('}')?)?).ok()
}

// ---------------------------------------------------------------- Ağ (src/ag.rs: Rust HTTP istemcisi)

fn hata_metni(govde: &str, kod: u16) -> String {
    let m = json_icinden(govde).and_then(|j| {
        let e = &j["error"];
        e["message"].as_str().or(e.as_str()).or(j["message"].as_str()).map(str::to_owned)
    });
    m.unwrap_or_else(|| {
        let g = govde.trim();
        if g.is_empty() { format!("HTTP {kod}") } else { g.chars().take(160).collect() }
    })
}

fn al(i: &Istek, sure: u64) -> Result<String, String> {
    let mut govde = Vec::new();
    let d = ag::gonder(i, Duration::from_secs(sure), &Kol::default(), |b| govde.extend_from_slice(b))?;
    let govde = String::from_utf8_lossy(&govde).into_owned();
    if d < 400 { Ok(govde) } else { Err(hata_metni(&govde, d)) }
}

fn basliklar(s: Saglayici, anahtar: Option<&str>) -> Vec<String> {
    match (s, anahtar) {
        (Anthropic, Some(k)) => vec![format!("x-api-key: {k}"), "anthropic-version: 2023-06-01".into()],
        (Anthropic, None) => vec!["anthropic-version: 2023-06-01".into()],
        (_, Some(k)) => vec![format!("Authorization: Bearer {k}")],
        _ => Vec::new(),
    }
}

fn boyut(b: f64) -> String {
    format!("{:.1} GB", b / 1e9).replace('.', ",")
}

/// Sağlayıcının hata metni anahtarı yankılarsa ekrana anahtar yazılmaz.
fn anahtarsiz(e: String, anahtar: Option<&str>) -> String {
    match anahtar.filter(|k| !k.is_empty()) {
        Some(k) => e.replace(k, "•••"),
        None => e,
    }
}

/// Sağlayıcının model listesi; yerel sunucular kapalıysa hemen "Bağlanılamadı" döner.
pub fn modeller(s: Saglayici, anahtar: Option<&str>) -> Result<Vec<Model>, String> {
    let liste = |url: String, sure| {
        al(&Istek { url: &url, basliklar: &basliklar(s, anahtar), govde: None }, sure)
            .map_err(|e| anahtarsiz(e, anahtar))
    };
    let mut o: Vec<Model> = match s {
        Apple => match apple_durum() {
            Ok(()) => vec![Model { ad: "Apple Foundation Model".into(), not: "~3B · sistemde".into() }],
            Err(e) => return Err(e),
        },
        Ollama => {
            let j: Json =
                serde_json::from_str(&liste("http://localhost:11434/api/tags".into(), 2)?).map_err(|_| "Okunamadı")?;
            let m = j["models"].as_array().into_iter().flatten();
            m.filter_map(|m| {
                let ad = m["name"].as_str()?.to_owned();
                let not =
                    [m["size"].as_f64().map(boyut), m["details"]["quantization_level"].as_str().map(str::to_owned)];
                Some(Model { ad, not: not.into_iter().flatten().collect::<Vec<_>>().join(" · ") })
            })
            .collect()
        }
        _ => {
            let url =
                if s == Anthropic { format!("{}/models?limit=1000", s.kok()) } else { format!("{}/models", s.kok()) };
            let sure = if s.yerel() { 2 } else { 15 };
            let j: Json = serde_json::from_str(&liste(url, sure)?).map_err(|_| "Okunamadı")?;
            let m = j["data"].as_array().into_iter().flatten();
            m.filter_map(|m| {
                let ad = m["id"].as_str()?.to_owned();
                let not = m["display_name"].as_str().or(m["owned_by"].as_str()).unwrap_or_default().to_owned();
                Some(Model { ad, not })
            })
            .collect()
        }
    };
    o.sort_by(|a, b| a.ad.cmp(&b.ad));
    o.dedup_by(|a, b| a.ad == b.ad);
    Ok(o)
}

// ---------------------------------------------------------------- Apple Foundation Models (fm-rs, süreç içinde)

pub fn apple_durum() -> Result<(), String> {
    let m = SystemLanguageModel::new().map_err(|e| e.to_string())?;
    match m.availability() {
        ModelAvailability::Available => Ok(()),
        ModelAvailability::AppleIntelligenceNotEnabled => Err("Apple Intelligence kapalı".into()),
        ModelAvailability::ModelNotReady => Err("Model iniyor".into()),
        ModelAvailability::DeviceNotEligible => Err("Bu Mac desteklemiyor".into()),
        _ => Err("Kullanılamıyor".into()),
    }
}

fn apple_sohbet(sistem: &str, soru: &str, kol: &Kol, f: &mut (impl FnMut(&str) + Send)) -> Result<String, String> {
    apple_durum()?;
    let m = SystemLanguageModel::new().map_err(|e| e.to_string())?;
    let oturum = Session::with_instructions(&m, sistem).map_err(|e| e.to_string())?;
    let tutamak = oturum.cancellation_handle();
    kol.bagla(move || tutamak.cancel());
    let mut tam = String::new();
    let r = oturum.stream_response(soru, &GenerationOptions::default(), |p| {
        tam += p;
        f(p);
    });
    // Yarıda kesilen cevap başarı sayılmaz: kartta hata görünür, yarım metin nota yazılamaz.
    match r {
        _ if kol.iptal_mi() => Err("İptal edildi".into()),
        Err(e) => Err(e.to_string()),
        Ok(_) => Ok(tam),
    }
}

// ---------------------------------------------------------------- Anahtar Zinciri

const SERVIS: &str = "app.not-sohbeti";

/// Anahtar Zinciri'nde öğe yok (errSecItemNotFound).
const YOK: i32 = -25300;

/// `Ok(None)`: anahtar kayıtlı değil. Kilitli zincir, erişim reddi gibi hatalar "yok" sayılmaz, nedeniyle döner.
fn anahtar_oku(servis: &str, hesap: &str) -> Result<Option<String>, String> {
    match passwords::get_generic_password(servis, hesap) {
        Ok(b) => Ok(Some(String::from_utf8_lossy(&b).trim().to_owned()).filter(|k| !k.is_empty())),
        Err(e) if e.code() == YOK => Ok(None),
        Err(e) => Err(format!("Anahtar Zinciri okunamadı (OSStatus {})", e.code())),
    }
}

fn anahtar_yaz_(servis: &str, hesap: &str, k: &str) -> Result<(), String> {
    if k.is_empty() || k.chars().any(char::is_whitespace) {
        return Err("Anahtar geçersiz".into());
    }
    passwords::set_generic_password(servis, hesap, k.as_bytes()).map_err(|_| "Anahtar Zinciri'ne yazılamadı")?;
    Ok(())
}

pub fn anahtar(s: Saglayici) -> Result<Option<String>, String> {
    anahtar_oku(SERVIS, s.kisa())
}

pub fn anahtar_yaz(s: Saglayici, k: &str) -> Result<(), String> {
    anahtar_yaz_(SERVIS, s.kisa(), k)
}

pub fn anahtar_sil(s: Saglayici) -> Result<(), String> {
    match passwords::delete_generic_password(SERVIS, s.kisa()) {
        Err(e) if e.code() != YOK => Err(format!("Anahtar silinemedi (OSStatus {})", e.code())),
        _ => Ok(()),
    }
}

// ---------------------------------------------------------------- Sohbet (akışlı)

pub use ag::{Kol, iptal};

/// `f`'e gelen her metin parçasını verir. Bitince tam metni döndürür.
pub fn sohbet(
    s: Saglayici,
    model: &str,
    sistem: &str,
    soru: &str,
    kol: &Kol,
    mut f: impl FnMut(&str) + Send,
) -> Result<String, String> {
    let anahtar = if s.yerel() { None } else { Some(anahtar(s)?.ok_or("API anahtarı yok")?) };
    // Qwen3 düşünme adımını atlasın: kısa işlerde cevap birkaç kat hızlanır.
    let ek = if s != Apple && model.to_lowercase().contains("qwen3") { "\n/no_think" } else { "" };
    let soru = &format!("{soru}{ek}");
    if s == Apple {
        return apple_sohbet(sistem, soru, kol, &mut f);
    }
    let (url, govde, sure) = if s == Anthropic {
        let g = serde_json::json!({"model": model, "max_tokens": 2048, "stream": true, "system": sistem,
            "messages": [{"role": "user", "content": soru}]});
        (format!("{}/messages", s.kok()), g, 180)
    } else {
        let g = serde_json::json!({"model": model, "stream": true,
            "messages": [{"role": "system", "content": sistem}, {"role": "user", "content": soru}]});
        (format!("{}/chat/completions", s.kok()), g, 300)
    };
    let govde = govde.to_string();
    let basliklar = basliklar(s, anahtar.as_deref());
    let i = Istek { url: &url, basliklar: &basliklar, govde: Some(&govde) };
    let mut tam = String::new();
    let mut ham = String::new(); // akış olmayan satırlar ve hata olayı: hata gövdesi
    let (mut bitti, mut sorun) = (false, None);
    let mut tampon: Vec<u8> = Vec::new();
    let mut satir = String::new();
    let durum = ag::gonder(&i, Duration::from_secs(sure), kol, |b| {
        tampon.extend_from_slice(b);
        utf8_aktar(&mut tampon, &mut satir);
        while let Some(i) = satir.find('\n') {
            let l: String = satir.drain(..=i).collect();
            let l = l.trim();
            let Some(v) = l.strip_prefix("data:").map(str::trim) else {
                if !l.is_empty() && !l.starts_with("event:") && !l.starts_with(':') && ham.len() < 4096 {
                    ham += l;
                }
                continue;
            };
            // Bitiş işaretinden (`[DONE]`, Anthropic `message_stop`) sonra gelen yok sayılır.
            if bitti || v == "[DONE]" {
                bitti = true;
                continue;
            }
            let Ok(j) = serde_json::from_str::<Json>(v) else {
                sorun = Some("Cevap akışı bozuk");
                continue;
            };
            if j.get("error").is_some() || j["type"] == "error" {
                ham += v;
                continue;
            }
            let neden = [&j["choices"][0]["finish_reason"], &j["delta"]["stop_reason"]].map(|r| r.as_str());
            if neden.iter().any(|r| matches!(r, Some("length" | "max_tokens"))) {
                sorun = Some("Cevap uzunluk sınırında kesildi");
            }
            bitti = j["type"] == "message_stop";
            let t =
                if s == Anthropic { j["delta"]["text"].as_str() } else { j["choices"][0]["delta"]["content"].as_str() };
            if let Some(t) = t.filter(|t| !t.is_empty()) {
                tam += t;
                f(t);
            }
        }
    });
    // Bitiş işareti gelmeden kopan, bozuk ya da uzunluk sınırında kesilen akış başarı sayılmaz: yarım metin nota yazılamaz.
    match durum {
        Ok(d) if d < 400 && ham.is_empty() => match sorun {
            None if bitti => Ok(tam),
            s => Err(s.unwrap_or("Cevap yarıda kaldı").into()),
        },
        Ok(d) => Err(anahtarsiz(hata_metni(&format!("{ham}{satir}"), d), anahtar.as_deref())),
        Err(e) => Err(e),
    }
}

/// Tampondaki tam UTF-8'i `satir`a aktarır: yarım harf sonraki okumaya kalır, geçersiz bayt "�" olur, tampon büyümez.
fn utf8_aktar(tampon: &mut Vec<u8>, satir: &mut String) {
    while !tampon.is_empty() {
        let n =
            std::str::from_utf8(tampon).map_or_else(|e| e.valid_up_to() + e.error_len().unwrap_or(0), |_| tampon.len());
        if n == 0 {
            break;
        }
        *satir += &String::from_utf8_lossy(&tampon[..n]);
        tampon.drain(..n);
    }
}

/// Düşünen modellerin `<think>…</think>` bölümünü gizler (akış sürerken yarım blok da gizlenir).
pub fn dusunmesiz(s: &str) -> String {
    let mut o = String::new();
    let mut k = s;
    while let Some(i) = k.find("<think>") {
        o += &k[..i];
        match k[i..].find("</think>") {
            Some(j) => k = &k[i + j + 8..],
            None => return o.trim().to_owned(),
        }
    }
    o += k;
    o.trim().to_owned()
}

// ---------------------------------------------------------------- Ayarlar (düz metin, anahtar hariç)

#[derive(Clone, Debug, PartialEq)]
pub struct Ayarlar {
    pub acik: bool,
    /// Etkin sağlayıcı ve model.
    pub secim: Option<(Saglayici, String)>,
    /// Ayarlar ekranında açık duran bulut sağlayıcı.
    pub bulut: Saglayici,
    /// Yeni nota kategori ve hatırlatma önerisi (yalnız yerel modelde); varsayılan kapalı.
    pub oneri: bool,
}

impl Default for Ayarlar {
    fn default() -> Self {
        Self { acik: false, secim: None, bulut: OpenAi, oneri: false }
    }
}

impl Ayarlar {
    pub fn oku(dizin: &Path) -> Self {
        let s = std::fs::read_to_string(dizin.join("zeka.txt")).unwrap_or_default();
        let deger = |k: &str| s.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).unwrap_or_default();
        let secim = Saglayici::bul(deger("saglayici")).map(|x| (x, deger("model").to_owned()));
        Self {
            acik: deger("acik") == "1" && secim.is_some(),
            secim,
            bulut: Saglayici::bul(deger("bulut")).unwrap_or(OpenAi),
            oneri: deger("oneri") == "1",
        }
    }
    /// `zeka.txt` içeriği; çekirdek yalnız değişince arkada atomik yazar.
    pub fn metin(&self) -> String {
        let (s, m) = self.secim.as_ref().map_or(("", ""), |(s, m)| (s.kisa(), m.as_str()));
        let (a, o) = (u8::from(self.acik), u8::from(self.oneri));
        format!("acik={a}\nsaglayici={s}\nmodel={m}\nbulut={}\noneri={o}\n", self.bulut.kisa())
    }
    /// Çalışmaya hazır seçim: yapay zekâ açık ve model seçili.
    pub fn etkin(&self) -> Option<(Saglayici, &str)> {
        self.secim.as_ref().filter(|_| self.acik).map(|(s, m)| (*s, m.as_str()))
    }
}

/// Model listesi önbelleği: sağlayıcı başına bir dosya, 24 saat geçerli.
pub fn onbellek_oku(dizin: &Path, s: Saglayici) -> Option<Vec<Model>> {
    let t = std::fs::read_to_string(dizin.join(format!("modeller-{}.txt", s.kisa()))).ok()?;
    let mut l = t.lines();
    let zaman: i64 = l.next()?.parse().ok()?;
    (jiff::Timestamp::now().as_second() - zaman < 86_400)
        .then(|| l.filter_map(|x| x.split_once('\t')).map(|(a, n)| Model { ad: a.into(), not: n.into() }).collect())
}

/// Önbellek dosyası ve içeriği; çekirdek arkada yazar.
pub fn onbellek(dizin: &Path, s: Saglayici, m: &[Model]) -> (std::path::PathBuf, Vec<u8>) {
    let mut t = format!("{}\n", jiff::Timestamp::now().as_second());
    for x in m {
        t += &format!("{}\t{}\n", x.ad, x.not.replace(['\t', '\n'], " "));
    }
    (dizin.join(format!("modeller-{}.txt", s.kisa())), t.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "Anahtar Zinciri'ne (sahte servis adıyla) yazar ve siler"]
    fn anahtar_zinciri() {
        let servis = format!("app.not-sohbeti.test-{}", std::process::id());
        assert_eq!(anahtar_oku(&servis, "x"), Ok(None));
        assert!(anahtar_yaz_(&servis, "x", "a b").is_err());
        assert_eq!(anahtar_yaz_(&servis, "x", "sk-sahte-1"), Ok(()));
        assert_eq!(anahtar_yaz_(&servis, "x", "sk-sahte-2"), Ok(()));
        assert_eq!(anahtar_oku(&servis, "x"), Ok(Some("sk-sahte-2".into())));
        assert!(passwords::delete_generic_password(&servis, "x").is_ok());
        assert_eq!(anahtar_oku(&servis, "x"), Ok(None));
    }

    #[test]
    fn json_cozulur() {
        let j = json_icinden("Tabii: {\"a\": [1, {\"b\": \"çğ\\n\"}]} umarım").unwrap_or(Json::Null);
        assert_eq!(j["a"][1]["b"].as_str(), Some("çğ\n"));
        assert!(json_icinden("açıklama yok").is_none());
    }

    #[test]
    fn utf8_tampon_buyumez() {
        let (mut t, mut s) = (b"a\xffb\xc3".to_vec(), String::new());
        utf8_aktar(&mut t, &mut s);
        assert_eq!((s.as_str(), t.as_slice()), ("a\u{fffd}b", &b"\xc3"[..]));
        t.push(0xa7);
        utf8_aktar(&mut t, &mut s);
        assert_eq!((s.as_str(), t.len()), ("a\u{fffd}bç", 0));
    }

    #[test]
    fn hata_metninde_anahtar_gorunmez() {
        let e = anahtarsiz("Incorrect API key provided: sk-ornek-1".into(), Some("sk-ornek-1"));
        assert_eq!(e, "Incorrect API key provided: •••");
        assert_eq!(anahtarsiz("x".into(), None), "x");
    }

    #[test]
    fn dusunme_gizlenir() {
        assert_eq!(dusunmesiz("<think>hmm</think>\nCevap"), "Cevap");
        assert_eq!(dusunmesiz("<think>yarım"), "");
    }
}
