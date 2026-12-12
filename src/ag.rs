//! Küçük HTTP/1.1 istemcisi: `http` ve `https` (macOS Secure Transport, sistem kökleri), akışlı gövde, bağlanma ve
//! toplam zaman aşımı, soketi kapatarak anında iptal. Yalnız yapay zekâ çağrıları için; yönlendirme ve sıkıştırma yok.

use security_framework::secure_transport::ClientBuilder;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    net::{Shutdown, TcpStream, ToSocketAddrs},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// Çalışan isteğin iptal tutamağı: Esc soketi kapatır, bekleyen okuma hemen döner.
#[derive(Default)]
pub struct KolIc {
    iptal: AtomicBool,
    kes: Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

pub type Kol = Arc<KolIc>;

impl std::fmt::Debug for KolIc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Kol(iptal: {})", self.iptal_mi())
    }
}

impl KolIc {
    pub fn iptal_mi(&self) -> bool {
        self.iptal.load(Ordering::SeqCst)
    }

    /// Bayrak kilit altında okunur: `iptal` ile yarışta kesme eylemi ya burada ya orada çalışır, kaybolmaz.
    fn kur(&self, f: impl FnOnce() + Send + 'static) {
        let Ok(mut k) = self.kes.lock() else { return };
        if self.iptal_mi() {
            drop(k);
            return f();
        }
        *k = Some(Box::new(f));
    }

    /// Kesme eylemi yerine getirilmişse tutamak boşalır.
    pub fn birak(&self) {
        if let Ok(mut k) = self.kes.lock() {
            *k = None;
        }
    }

    /// Dışarıdan kesme eylemi bağlar (Apple modeli gibi soket olmayan işler için).
    pub fn bagla(&self, f: impl FnOnce() + Send + 'static) {
        self.kur(f);
    }
}

pub fn iptal(k: &Kol) {
    let f = k.kes.lock().ok().and_then(|mut g| {
        k.iptal.store(true, Ordering::SeqCst);
        g.take()
    });
    if let Some(f) = f {
        f();
    }
}

/// Yanıt gövdesinin üst sınırı: sunucu belleği şişiremez.
const GOVDE_SINIRI: usize = 32 << 20;

pub struct Istek<'a> {
    pub url: &'a str,
    pub basliklar: &'a [String],
    pub govde: Option<&'a str>,
}

/// `(https mi, sunucu, kapı, yol)`.
fn ayir(url: &str) -> Option<(bool, &str, u16, &str)> {
    let (https, r) = match url.split_once("://")? {
        ("https", r) => (true, r),
        ("http", r) => (false, r),
        _ => return None,
    };
    let (yetki, yol) = r.find('/').map_or((r, "/"), |i| (&r[..i], &r[i..]));
    let (sunucu, kapi) = match yetki.rsplit_once(':') {
        Some((s, k)) => (s, k.parse().ok()?),
        None => (yetki, if https { 443 } else { 80 }),
    };
    (!sunucu.is_empty()).then_some((https, sunucu, kapi, yol))
}

/// Toplam süreden kalan; süre dolduysa zaman aşımı.
fn kalan(bitis: Instant) -> io::Result<Duration> {
    bitis.checked_duration_since(Instant::now()).filter(|k| !k.is_zero()).ok_or(io::ErrorKind::TimedOut.into())
}

fn baglan(sunucu: &str, kapi: u16, bitis: Instant) -> Result<TcpStream, String> {
    let adresler = (sunucu, kapi).to_socket_addrs().map_err(|_| "Bağlanılamadı")?;
    adresler
        .into_iter()
        .find_map(|a| TcpStream::connect_timeout(&a, kalan(bitis).ok()?.min(Duration::from_secs(3))).ok())
        .ok_or_else(|| "Bağlanılamadı".to_owned())
}

/// Her okuma ve yazma toplam süreden kalan kadar bekler: damla damla yazan sunucu süreyi uzatamaz.
struct Sureli(TcpStream, Instant);

impl Read for Sureli {
    fn read(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.0.set_read_timeout(Some(kalan(self.1)?))?;
        self.0.read(b)
    }
}

impl Write for Sureli {
    fn write(&mut self, b: &[u8]) -> io::Result<usize> {
        self.0.set_write_timeout(Some(kalan(self.1)?))?;
        self.0.write(b)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

trait Akis: Read + Write {}
impl<T: Read + Write> Akis for T {}

type Okur = BufReader<Box<dyn Akis>>;

/// Tek başlık ya da parça satırı; 8 KiB'tan uzunu bozuk sayılır.
fn satir_oku(o: &mut Okur, s: &mut String, kol: &Kol) -> Result<usize, String> {
    s.clear();
    let n = o.by_ref().take(8192).read_line(s).map_err(|e| hata(kol, &e))?;
    if n == 8192 && !s.ends_with('\n') {
        return Err("Yanıt bozuk".into());
    }
    Ok(n)
}

fn koptu(kol: &Kol) -> String {
    (if kol.iptal_mi() { "İptal edildi" } else { "Bağlantı koptu" }).into()
}

fn hata(kol: &Kol, e: &io::Error) -> String {
    match e.kind() {
        _ if kol.iptal_mi() => "İptal edildi".into(),
        io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut => "Zaman aşımı".into(),
        _ => format!("Bağlantı koptu: {e}"),
    }
}

/// İsteği gönderir; gövde geldikçe `f`'e verilir. Dönen sayı HTTP durum kodudur (hata gövdesi de `f`'e gelir).
pub fn gonder(i: &Istek, sure: Duration, kol: &Kol, mut f: impl FnMut(&[u8])) -> Result<u16, String> {
    let (https, sunucu, kapi, yol) = ayir(i.url).ok_or("Adres geçersiz")?;
    if kol.iptal_mi() {
        return Err("İptal edildi".into());
    }
    let bitis = Instant::now() + sure;
    let tcp = baglan(sunucu, kapi, bitis)?;
    let _ = tcp.set_nodelay(true);
    if let Ok(kes) = tcp.try_clone() {
        kol.kur(move || {
            let _ = kes.shutdown(Shutdown::Both);
        });
    }
    let tcp = Sureli(tcp, bitis);
    let akis: Box<dyn Akis> = if https {
        let s = ClientBuilder::new().handshake(sunucu, tcp).map_err(|_| "Güvenli bağlantı kurulamadı")?;
        Box::new(s)
    } else {
        Box::new(tcp)
    };
    let mut o = BufReader::new(akis);
    let mut istek = format!(
        "{} {yol} HTTP/1.1\r\nHost: {sunucu}\r\nConnection: close\r\nUser-Agent: not-sohbeti\r\n",
        if i.govde.is_some() { "POST" } else { "GET" }
    );
    for b in i.basliklar {
        istek += &format!("{b}\r\n");
    }
    if let Some(g) = i.govde {
        istek += &format!("Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{g}", g.len());
    } else {
        istek += "\r\n";
    }
    let w = o.get_mut();
    w.write_all(istek.as_bytes()).and_then(|()| w.flush()).map_err(|e| hata(kol, &e))?;
    let sonuc = yanit(&mut o, kol, &mut f);
    kol.birak();
    sonuc
}

fn yanit(o: &mut Okur, kol: &Kol, f: &mut impl FnMut(&[u8])) -> Result<u16, String> {
    let mut satir = String::new();
    satir_oku(o, &mut satir, kol)?;
    let durum: u16 =
        satir.split_whitespace().nth(1).and_then(|d| d.parse().ok()).ok_or_else(|| {
            if kol.iptal_mi() { "İptal edildi".to_owned() } else { "Sunucu yanıt vermedi".to_owned() }
        })?;
    let (mut parcali, mut uzunluk) = (false, None::<usize>);
    loop {
        satir_oku(o, &mut satir, kol)?;
        let l = satir.trim().to_lowercase();
        if l.is_empty() {
            break;
        }
        if let Some(v) = l.strip_prefix("transfer-encoding:") {
            parcali = v.contains("chunked");
        } else if let Some(v) = l.strip_prefix("content-length:") {
            uzunluk = v.trim().parse().ok();
        }
    }
    let (mut tampon, mut toplam) = ([0u8; 8192], 0);
    let mut oku = |o: &mut Okur, en_cok: usize| -> Result<usize, String> {
        let n = o.read(&mut tampon[..en_cok.min(8192)]).map_err(|e| hata(kol, &e))?;
        toplam += n;
        if toplam > GOVDE_SINIRI {
            return Err("Yanıt çok büyük".into());
        }
        f(&tampon[..n]);
        Ok(n)
    };
    if parcali {
        loop {
            if satir_oku(o, &mut satir, kol)? == 0 {
                return Err(koptu(kol));
            }
            let boyut = satir.trim().split(';').next().unwrap_or_default();
            let mut kalan = usize::from_str_radix(boyut, 16).map_err(|_| "Yanıt bozuk")?;
            if kalan == 0 {
                break;
            }
            while kalan > 0 {
                match oku(o, kalan)? {
                    0 => return Err(koptu(kol)),
                    n => kalan -= n,
                }
            }
            satir_oku(o, &mut satir, kol)?;
        }
    } else {
        let mut kalan = uzunluk.unwrap_or(usize::MAX);
        while kalan > 0 {
            match oku(o, kalan)? {
                0 => break,
                n => kalan -= n,
            }
        }
        if kol.iptal_mi() || kalan > 0 && uzunluk.is_some() {
            return Err(koptu(kol));
        }
    }
    Ok(durum)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{net::TcpListener, thread};

    /// Tek bağlantılık sahte sunucu: istek gövdesini okur, `yanit` baytlarını parça parça yazar.
    fn sunucu(parcalar: Vec<&'static [u8]>, bekle: u64) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| unreachable!("{e}"));
        let adres = format!("http://127.0.0.1:{}/x?y=1", l.local_addr().map_or(0, |a| a.port()));
        thread::spawn(move || {
            let Ok((mut s, _)) = l.accept() else { return };
            let mut r = BufReader::new(s.try_clone().unwrap_or_else(|e| unreachable!("{e}")));
            let mut uzun = 0;
            loop {
                let mut x = String::new();
                if r.read_line(&mut x).unwrap_or(0) == 0 || x.trim().is_empty() {
                    break;
                }
                if let Some(v) = x.to_lowercase().strip_prefix("content-length:") {
                    uzun = v.trim().parse().unwrap_or(0);
                }
            }
            let mut g = vec![0; uzun];
            let _ = r.read_exact(&mut g);
            for p in parcalar {
                let _ = s.write_all(p);
                let _ = s.flush();
                thread::sleep(Duration::from_millis(bekle));
            }
        });
        adres
    }

    fn al(url: &str, govde: Option<&str>, sure: u64, kol: &Kol) -> (Result<u16, String>, Vec<u8>) {
        let mut o = Vec::new();
        let i = Istek { url, basliklar: &["X-Deneme: 1".to_owned()], govde };
        (gonder(&i, Duration::from_secs(sure), kol, |b| o.extend_from_slice(b)), o)
    }

    #[test]
    fn adres_ayrilir() {
        assert_eq!(ayir("https://a.b/c?d"), Some((true, "a.b", 443, "/c?d")));
        assert_eq!(ayir("http://localhost:11434"), Some((false, "localhost", 11434, "/")));
        assert_eq!(ayir("ftp://a"), None);
    }

    #[test]
    fn parcali_govde_akar() {
        let u = sunucu(
            vec![
                b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n",
                b"7\r\nmerha",
                b"ba\r\n3\r\n \xc3\xa7\r\n0\r\n\r\n",
            ],
            30,
        );
        let (d, g) = al(&u, Some("{}"), 5, &Kol::default());
        assert_eq!((d, String::from_utf8_lossy(&g).into_owned()), (Ok(200), "merhaba ç".to_owned()));
    }

    #[test]
    fn uzunluklu_ve_hata_govdesi() {
        let u = sunucu(vec![b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\n\r\n{\"e\":\"x\"}"], 0);
        let (d, g) = al(&u, None, 5, &Kol::default());
        assert_eq!((d, g.len()), (Ok(404), 9));
    }

    #[test]
    fn baglanamayinca_ve_iptalde() {
        assert_eq!(al("http://127.0.0.1:1/", None, 2, &Kol::default()).0, Err("Bağlanılamadı".into()));
        let u = sunucu(vec![b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n", b"2\r\nab\r\n"], 3000);
        let kol = Kol::default();
        let k2 = kol.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_millis(300));
            iptal(&k2);
        });
        let bas = Instant::now();
        let (d, g) = al(&u, None, 20, &kol);
        assert_eq!((d, g.len()), (Err("İptal edildi".into()), 0));
        assert!(bas.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn toplam_sure_damla_damla_asilmaz() {
        let parca: &'static [u8] = b"1\r\na\r\n";
        let mut p: Vec<&'static [u8]> = vec![b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n"];
        p.extend(std::iter::repeat_n(parca, 40));
        let u = sunucu(p, 100);
        let bas = Instant::now();
        let (d, _) = al(&u, None, 1, &Kol::default());
        assert_eq!(d, Err("Zaman aşımı".into()));
        assert!(bas.elapsed() < Duration::from_millis(1600), "{:?}", bas.elapsed());
    }

    #[test]
    fn uzun_baslik_satiri_bozuk() {
        let uzun: &'static [u8] = Box::leak(vec![b'a'; 20_000].into_boxed_slice());
        let u = sunucu(vec![b"HTTP/1.1 200 OK\r\nX: ", uzun, b"\r\n\r\n"], 0);
        assert_eq!(al(&u, None, 5, &Kol::default()).0, Err("Yanıt bozuk".into()));
    }

    #[test]
    fn once_iptal_edilen_istek_baglanmaz() {
        let kol = Kol::default();
        iptal(&kol);
        assert_eq!(al("http://127.0.0.1:1/", None, 2, &kol).0, Err("İptal edildi".into()));
    }

    #[test]
    #[ignore = "internet ister"]
    fn https_sistem_kokleriyle() {
        let (d, g) = al("https://index.crates.io/config.json", None, 15, &Kol::default());
        assert_eq!(d, Ok(200));
        assert!(String::from_utf8_lossy(&g).contains("dl"));
    }
}

#[cfg(test)]
mod test {
    /// Sertifika denetimi: süresi geçmiş, yanlış adlı ve kendinden imzalı sertifika reddedilmeli.
    #[test]
    #[ignore = "ağ ister"]
    fn tls_dogrulama() {
        for (url, hata_beklenir) in [
            ("https://api.openai.com/v1/models", false),
            ("https://expired.badssl.com/", true),
            ("https://wrong.host.badssl.com/", true),
            ("https://self-signed.badssl.com/", true),
            ("https://untrusted-root.badssl.com/", true),
        ] {
            let i = super::Istek { url, basliklar: &[], govde: None };
            let r = super::gonder(&i, super::Duration::from_secs(15), &super::Kol::default(), |_| {});
            println!("{url}: {r:?}");
            // Ağ yoksa ya da DNS düşerse test geçmez: ret yalnız sertifika aşamasında olmalı.
            let beklenen = if hata_beklenir { Err("Güvenli bağlantı kurulamadı".to_owned()) } else { Ok(200) };
            assert_eq!(r.map(|_| 200), beklenen, "{url}");
        }
    }
}
