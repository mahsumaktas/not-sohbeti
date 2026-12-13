//! Uygulamanın durumu ve iş mantığı. Çerçeveden bağımsızdır: `U::guncelle(M)` bir ileti alır, durumu değiştirir ve
//! dışarıda yapılacak işleri (`Etki`) liste olarak döndürür; ekran katmanı (`ekran`) bu işleri yürütür.

use super::{
    COP, Defter, Not, SAYFA, TUMU, an, araliklar,
    gorunum::{self, Ekran},
    kok, parca, sade,
    zeka::{self, Model, Saglayici},
};
use jiff::Timestamp;
use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq)]
pub enum Ai {
    Parca(String),
    Bitti(Result<String, String>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Ayar {
    Ac,
    Kapat,
    Acik(bool),
    /// Yeni nota otomatik kategori önerisi.
    Oneri(bool),
    Bulut(Saglayici),
    Anahtar(String),
    AnahtarKaydet,
    AnahtarSil,
    Suzgec(String),
    Getir(Saglayici),
    Modeller(Saglayici, Result<Vec<Model>, String>),
    Sec(Saglayici, String),
    /// Anahtar Zinciri'ne arkada bakıldı: anahtar var mı.
    AnahtarVar(Saglayici, Result<bool, String>),
    AnahtarKaydedildi(Saglayici, Result<(), String>),
    AnahtarSilindi(Saglayici, Result<(), String>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum M {
    /// Yazma satırının bütün metni (ekran her değişiklikte bildirir).
    Yaz(String),
    Gonder,
    Tamamla,
    Kac,
    Serit,
    Sec(i64),
    DahaEski,
    Sar(u32),
    Oneri(isize),
    OneriSec(usize),
    KatNo(usize),
    Sekme(String),
    /// Sekmenin sağ tık menüsü: o kategoriye geçer, sonra işlemi yapar.
    KatIslem(String, KatIslem),
    Tema(bool),
    Git(i64),
    Dondur(i64),
    Isaret(i64, usize),
    Goster(i64, usize),
    /// Uzun notun "devamı" / "daralt" bağlantısı: katlı notu açar, açık notu katlar.
    Devami(i64),
    Kopya(String),
    Ac(String),
    Zil,
    Ai(Ai),
    AiUygula(bool),
    AiSekme(bool),
    OneriUygula(bool, bool),
    Ayar(Ayar),
    /// Uygulamadan çık (⌘Q).
    Kapat,
    /// Pencereye bırakılan dosyalar: .txt/.md içeriği not olur, görselde not dosya yolunu taşır.
    Birak(Vec<PathBuf>),
    /// Kimlik doğrulama bitti: `true` ise gizli değer gösterilir.
    Dogrulandi(i64, usize, bool),
    /// `:pano` sonucu: panodaki metin (yoksa `None`).
    Pano(Option<String>),
    /// Hazır metni yeni not yap (bırakılan metin, panodaki metin, Hizmetler menüsü).
    MetinEkle(String),
    /// Pencere kapandı: taslak not olur, uygulama arkada çalışmaya (hatırlatmalar, kısayol) devam eder.
    PencereKapandi,
    /// Arka disk işi bitti (eşitleme, ayar, otomatik yedek): yalnız hata ekrana çıkar.
    Disk(Result<(), String>),
    /// Arkada yeni dosya yazıldı (`:yedekle`, `:disa-aktar`): `(başarı, hata)` iletisi ve sonuç.
    Dosya((&'static str, &'static str), Result<PathBuf, String>),
    /// Sıkıştırılmış günlük arkada yazıldı (`:bosalt`).
    Bosaltildi(Result<(), String>),
    /// Arkada okunan bırakılmış dosyalar.
    Okundu(Okunan),
    /// Bildirim ekleme sonucu: `(gövde, sonuç)`; gösterilemeyen uygulamada durur.
    Bildirildi(String, Result<(), String>),
    /// Kaçan uyarılar okundu.
    KacanOkundu,
}

/// Kategori sekmesinin sağ tık menüsündeki işlemler.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KatIslem {
    /// Yazma satırını `:ad <mevcut ad>` ile doldurur.
    Ad,
    /// Yazma satırını `:simge ` ile doldurur ve emoji seçicisini açar.
    Simge,
    Sol,
    Sag,
    /// Varsayılan değilse varsayılan yapar, varsayılansa kaldırır.
    Varsayilan,
    Sil,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Okunan {
    pub kat: String,
    pub notlar: Vec<String>,
    /// Okunamayan, boş, desteklenmeyen ya da bütçe dolunca okunmayan dosyaların adı.
    pub atlanan: Vec<String>,
}

/// Bir bırakmada en çok bu kadar bayt okunur (binlerce dosya belleği şişirmez).
const OKUMA_BUTCESI: u64 = 16 << 20;

/// Bırakılan dosyaları okur (arkada): metin dosyası normal ve 1 MiB'tan küçükse ve not günlüğü değilse not olur; toplam
/// bayt bütçeyle sınırlı. Görselde not dosya yolunu taşır.
fn oku(liste: &[PathBuf], kat: String) -> Okunan {
    let mut r = Okunan { kat, ..Okunan::default() };
    let ad = |y: &Path| y.file_name().map_or_else(String::new, |a| a.to_string_lossy().into_owned());
    let mut kalan = OKUMA_BUTCESI;
    for (i, y) in liste.iter().enumerate() {
        match y.extension().map_or_else(String::new, |u| u.to_string_lossy().to_lowercase()).as_str() {
            "txt" | "md" | "markdown" => match crate::dosya_oku(y, DOSYA_SINIRI.min(kalan)) {
                Ok(b) => {
                    kalan -= b.len() as u64;
                    let m = String::from_utf8_lossy(&b).trim().to_owned();
                    if m.is_empty() || crate::gunluk_mu(&b) {
                        r.atlanan.push(ad(y));
                    } else {
                        r.notlar.push(m);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::FileTooLarge && kalan < DOSYA_SINIRI => {
                    r.atlanan.extend(liste[i..].iter().map(|x| ad(x)));
                    break;
                }
                Err(_) => r.atlanan.push(ad(y)),
            },
            u if GORSEL.contains(&u) => r.notlar.push(format!("🖼 {}", y.display())),
            _ => r.atlanan.push(ad(y)),
        }
    }
    r
}

/// Anahtar: `Debug` çıktısında görünmez.
#[derive(Clone)]
pub struct Sir(pub String);

impl std::fmt::Debug for Sir {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("•••")
    }
}

/// Arayüzü bekletmeyen disk ve Anahtar Zinciri işleri: ekran katmanı tek kuyrukta sırayla `yurut`ür, sonucu `M` olarak
/// geri verir.
#[derive(Debug)]
pub enum Arka {
    /// Günlüğün son yazımlarını diske indir.
    Esitle(fs::File),
    /// Dosyayı atomik yaz (0600): ayar, model önbelleği.
    Yaz(PathBuf, Vec<u8>),
    /// Dosyanın atomik kopyası (otomatik yedek).
    Kopya(PathBuf, PathBuf),
    /// Klasörde çakışmasız adla yeni dosya.
    Yeni {
        klasor: PathBuf,
        ad: String,
        uzanti: &'static str,
        icerik: Vec<u8>,
        ileti: (&'static str, &'static str),
    },
    /// Çöpü boşaltılmış günlüğü geçici dosyaya yaz (yerine koymak ön planda, `Defter::bosalt_bitir`).
    Sikistir(PathBuf, String),
    /// Bırakılan dosyaları oku: `(yollar, kategori)`.
    Oku(Vec<PathBuf>, String),
    AnahtarBak(Saglayici),
    AnahtarKaydet(Saglayici, Sir),
    AnahtarSil(Saglayici),
}

/// Arka işi yürütür (arka iş parçacığında; testlerde doğrudan).
pub fn yurut(is: Arka) -> M {
    let disk = |r: std::io::Result<()>| M::Disk(r.map_err(|e| e.to_string()));
    match is {
        Arka::Esitle(f) => disk(f.sync_all()),
        Arka::Yaz(y, b) => disk(crate::ozel_yaz(&y, &b)),
        Arka::Kopya(k, h) => disk(crate::ozel_doldur(&h, |f| std::io::copy(&mut fs::File::open(&k)?, f).map(drop))),
        Arka::Yeni { klasor, ad, uzanti, icerik, ileti } => {
            M::Dosya(ileti, crate::yeni_dosya(&klasor, &ad, uzanti, &icerik).map_err(|e| e.to_string()))
        }
        Arka::Sikistir(y, b) => M::Bosaltildi(crate::ozel_yaz(&y, b.as_bytes()).map_err(|e| e.to_string())),
        Arka::Oku(y, kat) => M::Okundu(oku(&y, kat)),
        Arka::AnahtarBak(s) => M::Ayar(Ayar::AnahtarVar(s, zeka::anahtar(s).map(|k| k.is_some()))),
        Arka::AnahtarKaydet(s, k) => M::Ayar(Ayar::AnahtarKaydedildi(s, zeka::anahtar_yaz(s, k.0.trim()))),
        Arka::AnahtarSil(s) => M::Ayar(Ayar::AnahtarSilindi(s, zeka::anahtar_sil(s))),
    }
}

/// Çekirdeğin dışarıdan istediği işler; ekran katmanı sırayla yürütür.
#[derive(Debug)]
pub enum Etki {
    Kopya(String),
    /// Bağlantıyı tarayıcıda aç.
    Ac(String),
    /// Yazma satırına odaklan.
    Odak,
    /// macOS emoji seçicisini aç (odak yazma satırında kalır).
    Palet,
    /// Yazma satırının metnini değiştir.
    Taslak(String),
    /// Sağlayıcının model listesini arkada getir (`true`: Anahtar Zinciri'ndeki anahtarla).
    Modeller(Saglayici, bool),
    /// Yapay zekâ isteğini arkada koştur; parçalar `M::Ai` olarak döner.
    Ai {
        saglayici: Saglayici,
        model: String,
        sistem: String,
        soru: String,
        kol: zeka::Kol,
    },
    /// Panodaki metni oku; sonuç `M::Pano` olarak döner.
    PanoOku,
    /// Menü çubuğu simgesinin menüsündeki en yakın hatırlatma satırları değişti.
    Menu(Vec<String>),
    /// Touch ID (ya da cihaz parolası) sor; sonuç `M::Dogrulandi` olarak döner.
    Dogrula(i64, usize),
    /// Çalışan yapay zekâ işini kes.
    Iptal(zeka::Kol),
    /// Ayarlardaki maskeli anahtar alanını (geri alma geçmişiyle) boşalt.
    AnahtarTemizle,
    /// Sıralı arka iş (`yurut`); sonucu `M` olarak döner.
    Arka(Arka),
    /// Pencereyi hep üstte duran şeride indir (`true`) ya da geri aç.
    Serit(bool),
    Bildir(String, String),
    /// En yakın hatırlatma anı: o ana kadar uyuyan tek zamanlayıcı; `None` ise zamanlayıcı yok.
    Zil(Option<i64>),
    Cik,
}

/// Yazma kutusunda ayrıca ele alınan tuşlar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tus {
    Enter,
    ShiftEnter,
    Esc,
    Tab,
    Yukari,
    Asagi,
    Sol,
    Sag,
}

pub const KOMUTLAR: [(&str, &str); 23] = [
    ("duzenle", "son ya da seçili notu düzenle"),
    ("sil", "son ya da seçili notu çöpe at"),
    ("kopyala", "son ya da seçili notu kopyala"),
    ("sabitle", "notu üst şeride sabitle ya da çıkar"),
    ("hatirlat", "16:45 · yarın 9 · cuma 14:30 · +30 dk · her gün 9 · her pazartesi 10 · her ay 1 9:00"),
    ("listele", "yapay zekâ: notu işaretlenebilir listeye çevir"),
    ("duzelt", "yapay zekâ: yazımı düzelt, kısa özet çıkar"),
    ("sor", "yapay zekâ: notlarına soru sor"),
    ("geri", "son işlemi geri al"),
    ("getir", "çöpteki notu geri getir"),
    ("cop", "çöpü aç"),
    ("bosalt", "çöpü kalıcı boşalt"),
    ("ad", "kategoriyi yeniden adlandır: :ad Yeni ad"),
    ("katsil", "kategorideki notları çöpe at"),
    ("simge", "kategorinin simgesi: :simge 🛒 (boş: kaldır)"),
    ("ayarlar", "yapay zekâ modelleri ve anahtarlar  ⌘,"),
    ("tema", "açık ya da koyu görünüm"),
    ("tasi", "kategoriyi sola ya da sağa taşı: :tasi sol | sag"),
    ("disa-aktar", "bütün notları Markdown dosyasına kaydet"),
    ("pano", "panodaki metni not yap"),
    ("yedekle", "defterin anlık kopyası: :yedekle ~/Documents/yedek"),
    ("serit", "şerit pencere aç/kapa  ⌘J"),
    ("zaman", "zaman makinesi: defteri geçmişe sar"),
];

/// Gizli notun tamamı için "Göster" düğmesinin numarası (satır numaralarıyla çakışmaz).
pub const GIZLI_NOT: usize = usize::MAX - 1;
/// `:yedekle` gizli içerik taşıyorsa kimlik doğrulaması bu işaretle istenir.
pub const YEDEK: usize = usize::MAX;
/// Kilitlenen gizli taslağı geri açmak için kimlik bu işaretle istenir.
pub const TASLAK: usize = usize::MAX - 2;

/// Bırakılan metin dosyası bunu geçerse atlanır.
const DOSYA_SINIRI: u64 = 1 << 20;
const GORSEL: [&str; 9] = ["png", "jpg", "jpeg", "heic", "heif", "tiff", "tif", "gif", "webp"];
/// Taslak kaydedilemeyince ⌘Q'nun ikinci basışta çıktığını anlatan ek.
const CIK_UYARI: &str = "çıkmak için yine ⌘Q";

const LISTELE: &str = "Notu işaretlenebilir listeye çevir. Nottaki her iş ya da alınacak şey ayrı madde olsun; bilgileri \
                       koru, yeni bilgi ekleme, açıklama yazma.\nÖrnek not: yarın toplantı var sunumu bitir alinin \
                       dosyasını yazdır kahve al\nÖrnek cevap:\nYarın toplantı\n- [ ] Sunumu bitir\n- [ ] Ali'nin \
                       dosyasını yazdır\n- [ ] Kahve al";
const DUZELT: &str = "Notun yazım, noktalama ve Türkçe karakter hatalarını düzelt; anlamı ve bilgileri değiştirme, ekleme \
                      yapma. Önce düzeltilmiş notu yaz, sonra '===' satırı, sonra tek cümlelik özet. Başlık ya da açıklama \
                      yazma.\nÖrnek not: annemi aramayi unutma doktor saat 3te\nÖrnek cevap:\nAnnemi aramayı unutma, \
                      doktor saat 3'te.\n===\nAnneyi arama ve doktor hatırlatması.";
const ANLAMSAL: &str = "Not araması için sorgudaki kavramın notlarda geçebilecek 5-12 Türkçe kelimesini ver: tek kelimeler, \
                        eşanlamlılar ve somut örnekler. Tarih ve zaman ifadelerini katma. Yalnız tek satır JSON: \
                        {\"kelimeler\": [...]}\nÖrnek sorgu: geçen ay ev giderleri\nÖrnek cevap: {\"kelimeler\": \
                        [\"fatura\", \"aidat\", \"kira\", \"elektrik\", \"doğalgaz\", \"su\", \"internet\", \"kombi\"]}";
const SOR: &str = "Kullanıcının notlarına dayanarak soruyu kısa ve net Türkçe cevapla. Yalnız verilen notları kullan, \
                   tahmin yürütme. Dayandığın notları [1] gibi numarayla belirt. Notlarda cevap yoksa 'Notlarında bu yok.' de.";
const ONERI: &str = "Notu sınıflandır. Yalnız tek satır JSON ver: {\"kategori\": listeden en uygun kategori ya da null, \
                     \"hatirlat\": notta gelecekte bir randevu ya da iş zamanı varsa \"YYYY-MM-DD HH:MM\", yoksa null}.";

/// `?acik`, `?hatirlatma`, `?bugun`: arama yerine hazır süzgeçler.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Akilli {
    Acik,
    Hatirlatma,
    Bugun,
}

impl Akilli {
    fn ad(self) -> &'static str {
        match self {
            Self::Acik => "açık maddeler",
            Self::Hatirlatma => "bekleyen hatırlatmalar",
            Self::Bugun => "bugün",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Tur {
    Listele,
    Duzelt,
    Sor,
    Anlamsal,
    Oneri,
}

/// Çalışan ya da biten yapay zekâ işi.
struct Is {
    tur: Tur,
    kaynak: Saglayici,
    model: String,
    metin: String,
    bitti: bool,
    hata: Option<String>,
    hedef: Option<i64>,
    kaynaklar: Vec<i64>,
    /// İşin dayandığı ilk metin: soru, arama sorgusu ya da hedef notun istek anındaki metni.
    ilk: String,
    ozet: bool,
}

struct Anlam {
    sorgu: String,
    kelimeler: Vec<String>,
    bas: Option<jiff::civil::Date>,
    son: Option<jiff::civil::Date>,
}

struct Onerim {
    id: i64,
    /// Notun öneri istendiği andaki hâli: not değişince öneri düşer.
    kaynak: Not,
    kat: Option<String>,
    hatirlat: Option<i64>,
}

enum Durum {
    Bakiliyor,
    Hazir(Vec<Model>),
    Hata(String),
}

struct AyarEkran {
    yerel: Vec<(Saglayici, Durum)>,
    bulut: Durum,
    anahtar: String,
    anahtar_var: bool,
    suzgec: String,
    hata: Option<String>,
}

impl AyarEkran {
    /// "Modelleri getir" etkin mi: anahtarsız bulutta istek çıkmaz.
    fn getir(&self, s: Saglayici) -> bool {
        s.yerel() || self.anahtar_var
    }
}

/// Tek yarık: her şey alttaki tek satırdan yönetilir; yapay zekâ isteğe bağlı.
pub struct U {
    pub defter: Result<Defter, String>,
    dizin: PathBuf,
    /// `:disa-aktar` dosyasının klasörü.
    pub disa: PathBuf,
    kat: String,
    taslak: String,
    /// Taslak gizli kategoride başladı: sekme değişse de gizli not olarak yazılır.
    taslak_gizli: bool,
    /// Girişten kaldırılmış gizli taslak `(düzenlenen not, metin)`: kimlikle geri gelir.
    kilitli: Option<(Option<i64>, String)>,
    duzen: Option<i64>,
    geri: Vec<(i64, Not)>,
    hata: Option<String>,
    ileti: Option<String>,
    sinir: usize,
    secili: Option<i64>,
    serit: bool,
    /// Zaman makinesi açıkken günlüğün kayıtları ve sarılan adım; kapanınca bellekten düşer.
    zaman: Option<(Vec<(i64, Not)>, usize)>,
    /// `#` ya da `:` yazılırken önerilerde imlecin durduğu sıra.
    imlec: usize,
    koyu: bool,
    tema_zorla: Option<bool>,
    goster: HashSet<(i64, usize)>,
    /// Elle açılmış uzun notlar; kalıcı değildir, uygulama açılınca hepsi katlıdır.
    acik_notlar: HashSet<i64>,
    /// Sonucu beklenen tek kimlik sorusu: başka, tekrar eden ya da pencere kapandıktan sonra gelen yanıt işlenmez.
    dogrula: Option<(i64, usize)>,
    yedek_bekle: Option<PathBuf>,
    zeka: zeka::Ayarlar,
    /// Diskteki `zeka.txt` içeriği: ayar yalnız değişince yazılır.
    zeka_son: String,
    ayar: Option<AyarEkran>,
    is_: Option<Is>,
    anlam: Option<Anlam>,
    oneri: Option<Onerim>,
    kol: zeka::Kol,
    /// Zamanlayıcının kurulu olduğu hatırlatma anı.
    zil_an: Option<i64>,
    /// Menü çubuğu menüsünün son gönderilen satırları.
    menu_son: Vec<String>,
    /// Notlar değişti: menü ve zamanlayıcı yalnız o zaman yeniden hesaplanır.
    zil_gerek: bool,
    /// Zilin kaydı yazılamadıysa bu ana kadar yeniden çalmaz.
    zil_ertele: i64,
    /// Gösterilemeyen ya da kaçırılan hatırlatmalar: okunana kadar ekranda.
    kacan: Vec<String>,
    etkiler: Vec<Etki>,
}

/// `?acik`: notun yalnız başlığı ve işaretsiz maddeleri kalır; hangi nottan geldiği başlık, kategori ve saatle belli olur.
fn acik_maddeler(b: &mut gorunum::Balon) {
    use gorunum::Satir;
    b.govde.retain(|s| matches!(s, Satir::Baslik(_) | Satir::Bolum { .. } | Satir::Madde { yapildi: false, .. }));
    b.genis = true;
    b.yayil = gorunum::yayilir(&b.govde);
}

/// Uzun notu katlama sınırı: bu kadar görünen satırdan (bkz. `gorunum::satir_olcusu`) uzun not katlanabilir.
pub const KATLA_SATIR: usize = 5;

fn kisalt(s: &str, n: usize) -> String {
    let ilk = s.lines().find(|l| !l.trim().is_empty()).unwrap_or_default().trim();
    if ilk.chars().count() > n { format!("{}…", ilk.chars().take(n).collect::<String>()) } else { ilk.to_owned() }
}

impl U {
    pub fn yeni(dizin: &Path) -> Self {
        let defter = Defter::ac(dizin).map_err(|e| format!("Notlar açılamadı: {e}"));
        let son = defter.iter().flat_map(|d| d.notlar.values()).rfind(|n| !n.silindi);
        let ileti = defter.as_ref().ok().and_then(|d| d.uyari.clone());
        let etkiler = defter.iter().filter_map(Defter::otomatik_yedek).map(Etki::Arka).collect();
        let zeka = zeka::Ayarlar::oku(dizin);
        // Açılışta varsayılan kategori seçilidir; yoksa ya da notu kalmadıysa son notun kategorisi.
        let acilis = defter.as_ref().ok().and_then(|d| d.varsayilan_acilis()).map(str::to_owned);
        Self {
            kat: acilis.unwrap_or_else(|| son.map_or("Notlar", |n| &n.kat).into()),
            defter,
            dizin: dizin.into(),
            disa: dizin.into(),
            taslak: String::new(),
            taslak_gizli: false,
            kilitli: None,
            duzen: None,
            geri: Vec::new(),
            hata: None,
            ileti,
            sinir: SAYFA,
            secili: None,
            serit: false,
            zaman: None,
            imlec: 0,
            koyu: true,
            tema_zorla: None,
            goster: HashSet::new(),
            acik_notlar: HashSet::new(),
            dogrula: None,
            yedek_bekle: None,
            zeka_son: zeka.metin(),
            zeka,
            ayar: None,
            is_: None,
            anlam: None,
            oneri: None,
            kol: zeka::Kol::default(),
            zil_an: None,
            menu_son: Vec::new(),
            zil_gerek: true,
            zil_ertele: 0,
            kacan: Vec::new(),
            etkiler,
        }
    }

    /// Açılışta yapılacak işler: yazma satırına odak ve ilk hatırlatma zamanlayıcısı.
    pub fn basla(&mut self) -> Vec<Etki> {
        self.etkiler.push(Etki::Odak);
        self.zil_kontrol();
        std::mem::take(&mut self.etkiler)
    }

    /// Menü çubuğu menüsünü o anki hatırlatmalarla kurmak için etki (simge sonradan kurulduğunda).
    pub fn menu_etkisi(&mut self) -> Vec<Etki> {
        self.menu_son = self.menu_satirlari();
        vec![Etki::Menu(self.menu_son.clone())]
    }

    /// Yazma satırının şu anki metni.
    pub fn taslak(&self) -> &str {
        &self.taslak
    }

    /// Pencere şerit kipinde mi.
    pub fn serit_mi(&self) -> bool {
        self.serit
    }

    /// Sistem koyu görünümde mi (zorlanan tema dahil).
    pub fn koyu_mu(&self) -> bool {
        self.koyu()
    }

    /// Yapay zekâ ayarları açık mı (odak için; bütün görünümü kurmadan).
    pub fn ayar_acik(&self) -> bool {
        self.ayar.is_some()
    }

    fn girdi(&self) -> String {
        self.taslak.trim().to_owned()
    }

    fn doldur(&mut self, s: &str) {
        self.taslak = s.to_owned();
        self.taslak_gizli &= !s.is_empty();
        self.etkiler.push(Etki::Taslak(s.to_owned()));
    }

    /// Düzenlenen not `?`, `#` ya da `:` ile başlasa da arama ve komut sayılmaz.
    fn aranan(&self) -> Option<String> {
        self.girdi().strip_prefix('?').map(|a| sade(a.trim())).filter(|a| !a.is_empty() && self.duzen.is_none())
    }

    fn akilli(&self) -> Option<Akilli> {
        match self.aranan()?.as_str() {
            "acik" => Some(Akilli::Acik),
            "hatirlatma" => Some(Akilli::Hatirlatma),
            "bugun" => Some(Akilli::Bugun),
            _ => None,
        }
    }

    /// `?#etiket`: metnindeki etikete (ve alt etiketlerine) göre süzme; `?#` herhangi bir etiketli notlar.
    fn etiket_suzgeci(&self) -> Option<String> {
        self.aranan()?.strip_prefix('#').map(|e| e.trim().to_owned())
    }

    fn akilli_liste(&self, a: Akilli) -> Vec<(i64, &Not)> {
        let Ok(d) = &self.defter else { return Vec::new() };
        let simdi = parca::simdi();
        let (bugun, tz) = (simdi.date(), simdi.time_zone().clone());
        let gun = |ms: i64| Timestamp::from_millisecond(ms).unwrap_or_default().to_zoned_datetime(tz.clone()).date();
        let uygun = |id: i64, n: &Not| {
            !n.silindi
                && !n.gizli_mi()
                && match a {
                    Akilli::Acik => {
                        let (y, t) = parca::sayac(&n.metin);
                        y < t
                    }
                    Akilli::Hatirlatma => n.hatirlat.is_some(),
                    Akilli::Bugun => gun(id) == bugun || n.hatirlat.is_some_and(|h| gun(h) == bugun),
                }
        };
        let mut o: Vec<(i64, &Not)> = d.notlar.iter().filter(|(i, n)| uygun(**i, n)).map(|(i, n)| (*i, n)).collect();
        if a == Akilli::Hatirlatma {
            o.sort_by_key(|x| x.1.hatirlat);
        }
        o
    }

    /// Bu sorgu için yapay zekânın çıkardığı anlam (Enter ile istenir).
    fn anlam(&self) -> Option<&Anlam> {
        self.anlam.as_ref().filter(|a| a.sorgu == self.girdi())
    }

    fn vurgu(&self) -> Vec<String> {
        if self.akilli().is_some() {
            return Vec::new();
        }
        match (self.anlam(), self.aranan()) {
            (Some(a), _) => a.kelimeler.clone(),
            (None, Some(a)) => vec![a],
            _ => Vec::new(),
        }
    }

    fn liste(&self, aranan: Option<&str>) -> Vec<(i64, &Not)> {
        if let Some(a) = self.akilli() {
            return self.akilli_liste(a);
        }
        let Ok(d) = &self.defter else { return Vec::new() };
        let kat = self.gorunen_kat();
        let cop = kat == COP;
        let anlam = self.anlam();
        let tz = parca::simdi().time_zone().clone();
        let uygun = |id: i64, n: &Not| {
            if aranan.is_none() && anlam.is_none() {
                return n.silindi == cop && (cop || kat == TUMU || n.kat == kat);
            }
            // Arama yalnız dışarı çıkabilen metinde yapılır: kilitli not ve gizli satır bulunmaz.
            let Some(t) = self.cikis(id, n, false).filter(|_| !n.silindi) else { return false };
            match (aranan, anlam) {
                (_, Some(a)) => {
                    let m = sade(&t);
                    let gun = Timestamp::from_millisecond(id).unwrap_or_default().to_zoned_datetime(tz.clone()).date();
                    let tarih = a.bas.is_none_or(|b| gun >= b) && a.son.is_none_or(|s| gun <= s);
                    tarih && (a.kelimeler.is_empty() || a.kelimeler.iter().any(|k| m.contains(k.as_str())))
                }
                (Some(a), None) if a.starts_with('#') => parca::etiket_var(&t, a[1..].trim()),
                (Some(a), None) => sade(&t).contains(a),
                (None, None) => false,
            }
        };
        d.notlar.iter().filter(|(i, n)| uygun(**i, n)).map(|(i, n)| (*i, n)).collect()
    }

    /// `#` ve `:` yazılırken beliren tamamlama önerileri: (ad, açıklama, tamamlanan).
    fn oneriler(&self) -> Vec<(String, String, String)> {
        let (g, Ok(d)) = (self.girdi(), &self.defter) else { return Vec::new() };
        if let Some(a) = g.strip_prefix('#') {
            let a = sade(a.trim());
            let hepsi = d.kategoriler(&self.kat);
            let yeni = !a.is_empty() && !hepsi.iter().any(|(k, _)| sade(k) == a) && a != sade(TUMU);
            let mut o: Vec<_> = (a.is_empty() || sade(TUMU).contains(&a))
                .then(|| (TUMU.to_owned(), String::new(), format!("#{TUMU}")))
                .into_iter()
                .collect();
            let k = hepsi.into_iter().filter(|(k, _)| k != COP && sade(k).contains(&a));
            o.extend(k.map(|(k, n)| (k.clone(), format!("{n} not"), format!("#{k}"))));
            if yeni {
                let ad = g[1..].trim();
                o.push((format!("+ {ad}"), "yeni kategori".into(), format!("#{ad}")));
            }
            return o;
        }
        let Some(a) = g.strip_prefix(':') else { return Vec::new() };
        let a = a.split(' ').next().unwrap_or_default();
        KOMUTLAR
            .iter()
            .filter(|(k, _)| k.starts_with(a))
            .map(|(k, s)| (format!(":{k}"), (*s).to_owned(), format!(":{k}")))
            .collect()
    }

    fn secilen(&self) -> Option<String> {
        let o = self.oneriler();
        o.get(self.imlec.min(o.len().saturating_sub(1))).map(|x| x.2.clone())
    }

    /// `#` yazılırken öneride duran kategori önizlenir; Enter'a basmadan notları görünür.
    fn gorunen_kat(&self) -> String {
        let on = (self.kip() == Some('#')).then(|| self.secilen()).flatten();
        on.map_or_else(|| self.kat.clone(), |k| k[1..].to_owned())
    }

    /// Sekmelerdeki kategoriler: çöp dışındakiler, not sayılarıyla.
    fn sekmeler(&self) -> Vec<(String, usize)> {
        let Ok(d) = &self.defter else { return Vec::new() };
        d.kategoriler(&self.kat).into_iter().filter(|k| k.0 != COP).collect()
    }

    fn koyu(&self) -> bool {
        self.tema_zorla.unwrap_or(self.koyu)
    }

    /// Kategori geçişlerinin tek yolu: seçim ve sayfa sıfırlanır, komut görünmeyen bir nota gitmez. Açık düzenleme
    /// geçişten önce kaydedilir (kaydedilemezse geçilmez): görünmeyen not sonradan değişmez.
    fn kat_gec(&mut self, k: impl Into<String>) {
        if self.duzen.is_some() && !self.girdi().is_empty() && !self.duzen_kaydet() {
            return;
        }
        (self.kat, self.sinir, self.secili, self.duzen) = (k.into(), SAYFA, None, None);
    }

    /// Kayıtları yazar; metni değişen notların açılmış gizli satırları yeniden kilitlenir. `geri`: kullanıcı işlemiyse
    /// geri alınabilir (zilin kendi yazımı geri alma kaydını ezmez).
    fn kaydet(&mut self, k: Vec<(i64, Not)>, geri: bool) -> bool {
        let Ok(d) = &mut self.defter else { return false };
        let degisen: HashSet<i64> =
            k.iter().filter(|(i, n)| d.notlar.get(i).is_none_or(|e| e.metin != n.metin)).map(|x| x.0).collect();
        self.zil_gerek = true;
        match d.yaz(k) {
            Ok(o) => {
                self.etkiler.extend(d.esitle_isi().map(Etki::Arka));
                if geri && !o.is_empty() {
                    self.geri = o;
                }
                self.goster.retain(|g| !degisen.contains(&g.0));
                self.hata = None;
                true
            }
            Err(e) => {
                self.hata = Some(format!("Kaydedilemedi: {e}"));
                false
            }
        }
    }

    fn yaz(&mut self, k: Vec<(i64, Not)>) -> bool {
        self.kaydet(k, true)
    }

    fn not_ref(&self, id: i64) -> Option<&Not> {
        self.defter.as_ref().ok()?.notlar.get(&id)
    }

    fn not_(&self, id: i64) -> Option<Not> {
        self.not_ref(id).cloned()
    }

    fn degistir(&mut self, id: i64, f: impl FnOnce(&mut Not)) -> bool {
        let Some(mut n) = self.not_(id) else { return false };
        f(&mut n);
        self.yaz(vec![(id, n)])
    }

    /// Yeni notun kategorisi: Tümü ve Çöp görünümünde "Notlar".
    fn yazilan_kat(&self) -> String {
        if self.kat == COP || self.kat == TUMU { "Notlar".into() } else { self.kat.clone() }
    }

    fn yeni_not(&mut self, metin: String, kat: Option<String>) -> Option<i64> {
        let id = self.defter.as_ref().ok()?.yeni_kimlik();
        let kat = kat.unwrap_or_else(|| self.yazilan_kat());
        self.yaz(vec![(id, Not { kat, metin, ..Not::default() })]).then_some(id)
    }

    /// Tek gizlilik kararı: notun ekrana ya da dışarı (pano, şerit, menü, bildirim, dışa aktarma, yedek, arama, model,
    /// zaman makinesi) çıkabilecek metni. Kilitli gizli not hiçbir yere çıkmaz (`None`), gizli satırlar maskelenir.
    /// `goster`: Göster (Touch ID) ile açılanlar açık kalsın mı; yalnız ekran ve pano için `true`.
    fn cikis<'a>(&self, id: i64, n: &'a Not, goster: bool) -> Option<Cow<'a, str>> {
        let acik = |no| goster && self.goster.contains(&(id, no));
        (!n.gizli_mi() || acik(GIZLI_NOT)).then(|| parca::maskele(&n.metin, acik))
    }

    /// Notta kimliksiz çıkamayan bir şey var mı (kilitli not ya da gizli satır).
    fn korunur(&self, id: i64, n: &Not) -> bool {
        self.cikis(id, n, false).is_none_or(|t| *t != *n.metin)
    }

    /// Tek satırlık önizleme (menü, bildirim, şerit, sabitler, kaynaklar).
    fn onizleme(&self, id: i64, n: &Not, uzunluk: usize) -> String {
        self.cikis(id, n, false).map_or_else(|| "🔒 Gizli not".to_owned(), |t| kisalt(&t, uzunluk))
    }

    fn kimlik_sor(&mut self, id: i64, no: usize) {
        self.dogrula = Some((id, no));
        self.etkiler.push(Etki::Dogrula(id, no));
    }

    /// Taslak gizli mi: gizli kategoride başladı ya da gizli notun düzenlemesi.
    fn taslak_korunur(&self) -> bool {
        self.taslak_gizli || self.duzen.and_then(|i| self.not_ref(i)).is_some_and(Not::gizli_mi)
    }

    /// Taslaktan yeni not (gizli taslak gizli yazılır); yazılınca giriş boşalır.
    fn taslak_not(&mut self) -> Option<i64> {
        let g = self.girdi();
        let n = Not { kat: self.yazilan_kat(), metin: g.strip_prefix('\\').unwrap_or(&g).into(), ..Not::default() };
        let id = self.defter.as_ref().ok()?.yeni_kimlik();
        self.yaz(vec![(id, Not { gizli: self.taslak_korunur(), ..n })]).then(|| self.doldur("")).map(|()| id)
    }

    /// Düzenlenen metin olduğu gibi (baştaki ve sondaki boşluklarıyla) nota yazılır: ön ek yorumlanmaz.
    fn duzen_kaydet(&mut self) -> bool {
        let (Some(id), t) = (self.duzen, self.taslak.clone()) else { return false };
        let ok = !t.trim().is_empty()
            && if self.not_ref(id).is_some() {
                self.degistir(id, |n| n.metin = t)
            } else {
                self.taslak_not().is_some()
            };
        if ok {
            self.duzen = None;
            self.doldur("");
        }
        ok
    }

    /// Gizli taslak girişten kalkar; boş satırda Enter kimlik sorup geri getirir.
    fn taslak_kilitle(&mut self) {
        if self.taslak_korunur() && !self.girdi().is_empty() {
            self.kilitli = Some((self.duzen.take(), std::mem::take(&mut self.taslak)));
            self.doldur("");
            self.ileti = Some("Gizli taslak kilitlendi · boş satırda Enter ile aç".into());
        }
    }

    /// Kapanışta (pencere, ⌘Q, menü) yalnız yazılmış taslak kaydedilir, model çalışmaz; komut ve arama silinir.
    /// Kaydedilemeyen gizli taslak kilitlenir, sonraki kapanışta yeniden denenir. Kaydedilemezse `false`.
    fn taslak_kaydet(&mut self) -> bool {
        if self.girdi().is_empty()
            && let Some((d, t)) = self.kilitli.take()
        {
            (self.duzen, self.taslak, self.taslak_gizli) = (d, t, true);
        }
        let g = self.girdi();
        let ok = match (self.duzen, g.chars().next()) {
            (_, None) => true,
            (Some(_), _) => self.duzen_kaydet(),
            (None, Some('?' | '#' | ':')) => {
                self.doldur("");
                true
            }
            (None, _) => self.taslak_not().is_some(),
        };
        if !ok {
            self.taslak_kilitle();
        }
        ok && self.kilitli.is_none()
    }

    fn gonder(&mut self) {
        let g = self.girdi();
        if self.duzen.is_some() {
            self.duzen_kaydet();
            return;
        }
        if g.is_empty() {
            if self.kilitli.is_some() {
                return self.kimlik_sor(0, TASLAK);
            }
            if matches!(&self.is_, Some(i) if i.bitti && i.hata.is_none() && matches!(i.tur, Tur::Listele | Tur::Duzelt))
            {
                self.isle(M::AiUygula(false));
            }
            return;
        }
        if g.starts_with('?') {
            if self.akilli().is_none() && self.etiket_suzgeci().is_none() {
                self.anlamsal(&g);
            }
            return;
        }
        if g.starts_with('#') {
            let secilen = self.secilen().unwrap_or_else(|| g.clone());
            let a = secilen[1..].trim();
            let Ok(d) = &self.defter else { return };
            if !a.is_empty() && a != COP {
                let var = d.kategoriler(&self.kat).into_iter().map(|k| k.0).find(|k| sade(k) == sade(a));
                self.kat_gec(if sade(a) == sade(TUMU) { TUMU.into() } else { var.unwrap_or_else(|| a.into()) });
                self.doldur("");
            }
            return;
        }
        if let Some(k) = g.strip_prefix(':') {
            let (ad, arg) = k.split_once(' ').map_or((k, ""), |(a, b)| (a, b.trim()));
            // Öneri kutusunda okla ya da tıklamayla seçilen komut uygulanır (yalnız ":" yazılmış olsa da).
            let secilen = self.secilen().unwrap_or_default();
            let ad = secilen.get(1..).unwrap_or(ad);
            let Some(&(ad, _)) = KOMUTLAR.iter().find(|(x, _)| !ad.is_empty() && x.starts_with(ad)) else {
                self.hata = Some(format!("Böyle komut yok: {g}"));
                return;
            };
            self.doldur("");
            let arg = arg.to_owned();
            return self.komut(ad, &arg);
        }
        if let Some(id) = self.taslak_not() {
            self.oneri_iste(id);
        }
    }

    fn klasor(arg: &str) -> Option<PathBuf> {
        let a = arg.trim().trim_matches(['"', '\'']);
        let yol = match a.strip_prefix('~') {
            Some(r) => std::env::home_dir()?.join(r.trim_start_matches('/')),
            None => PathBuf::from(a),
        };
        (!a.is_empty()).then_some(yol)
    }

    /// Bırakılan dosyalar tek kayıtta not olur.
    fn okundu(&mut self, r: Okunan) {
        let Ok(d) = &self.defter else { return };
        let ilk = d.yeni_kimlik();
        let kayit: Vec<(i64, Not)> = (r.notlar.into_iter().enumerate())
            .map(|(i, metin)| (ilk + i as i64, Not { kat: r.kat.clone(), metin, ..Not::default() }))
            .collect();
        let n = kayit.len();
        if n > 0 && !self.yaz(kayit) {
            return;
        }
        let ek = if r.atlanan.len() > 1 { " …" } else { "" };
        match (n, r.atlanan.first()) {
            (0, Some(a)) => self.hata = Some(format!("Eklenemedi: {a} (.txt, .md ve görsel olur)")),
            (0, None) => {}
            (_, Some(a)) => self.ileti = Some(format!("{n} not eklendi · atlanan: {a}{ek}")),
            (_, None) => self.ileti = Some(format!("{n} not eklendi")),
        }
    }

    /// `:yedekle <klasör>`: günlüğün anlık kopyası `not-sohbeti-<tarih>.txt` olur. Yedek bütün geçmişi taşır: herhangi
    /// bir sürümde gizli not ya da gizli satır varsa önce kimlik sorulur.
    fn yedekle(&mut self, arg: &str) {
        let (Some(k), Ok(d)) = (Self::klasor(arg), &self.defter) else {
            self.hata = Some("Klasörü yaz: :yedekle ~/Documents/yedek".into());
            return;
        };
        if self.dogrula.is_some() {
            self.hata = Some("Önce açık kimlik sorusunu yanıtla".into());
            return;
        }
        match d.gecmis().map(|g| g.iter().any(|(i, n)| self.korunur(*i, n))) {
            Ok(true) => {
                self.yedek_bekle = Some(k);
                self.kimlik_sor(0, YEDEK);
            }
            Ok(false) => self.yedek_yaz(&k),
            Err(e) => self.hata = Some(format!("Yedeklenemedi: {e}")),
        }
    }

    fn yedek_yaz(&mut self, k: &Path) {
        let Ok(d) = &self.defter else { return };
        match d.yedekle(k) {
            Ok(is) => self.etkiler.push(Etki::Arka(is)),
            Err(e) => self.hata = Some(format!("Yedeklenemedi: {e}")),
        }
    }

    /// Bırakılan dosyalar arkada okunur, tek kayıtta not olur (`okundu`); görselde not dosya yolunu taşır.
    fn birak(&mut self, yollar: &[PathBuf]) {
        let kat = self.yazilan_kat();
        self.etkiler.push(Etki::Arka(Arka::Oku(yollar.to_vec(), kat)));
    }

    fn komut(&mut self, ad: &str, arg: &str) {
        // Komut seçili nota gider (seçildiği arama kapansa da); seçim yoksa görünen listenin son notuna.
        let hedef = self.secili.filter(|s| self.not_ref(*s).is_some()).or_else(|| self.liste(None).last().map(|x| x.0));
        self.secili = None;
        let not = hedef.and_then(|id| Some((id, self.not_(id)?)));
        // Kopyalama ve düzenleme ekranda açık olan metinle olur: kilitli not ya da kapalı gizli satır kimlik ister.
        let acik = not.as_ref().is_some_and(|(id, n)| self.cikis(*id, n, true).is_some_and(|t| *t == *n.metin));
        let mut yaz = Vec::new();
        let mut yeni_ad = None;
        match (ad, not) {
            ("sil" | "getir", Some((id, n))) => yaz.push((id, Not { silindi: ad == "sil", ..n })),
            ("duzenle" | "kopyala", Some(_)) if !acik => self.hata = Some("Gizli not: önce Göster ile Touch ID".into()),
            ("listele" | "duzelt", Some((_, n))) if n.gizli_mi() => {
                self.hata = Some("Gizli not yapay zekâya gönderilmez".into());
            }
            ("duzenle", Some((id, n))) => {
                self.duzen = Some(id);
                if self.kat != TUMU {
                    self.kat = n.kat;
                }
                self.doldur(&n.metin);
            }
            ("kopyala", Some((_, n))) => return self.etkiler.push(Etki::Kopya(n.metin)),
            ("sabitle", Some((id, n))) => yaz.push((id, Not { sabit: !n.sabit, ..n })),
            ("hatirlat", Some((id, n))) => {
                if arg.is_empty() {
                    if n.hatirlat.is_some() {
                        yaz.push((id, Not { hatirlat: None, ..n }));
                    } else {
                        self.hata = Some("Zamanı yaz: :hatirlat 16:45".into());
                    }
                } else {
                    match parca::zaman_coz(arg, &parca::simdi()) {
                        Some(t) => yaz.push((id, Not { hatirlat: Some(t), ..n })),
                        None => self.hata = Some(format!("Zaman anlaşılmadı: {arg}")),
                    }
                }
            }
            ("listele" | "duzelt", Some((id, n))) => {
                let (tur, sistem) = if ad == "listele" { (Tur::Listele, LISTELE) } else { (Tur::Duzelt, DUZELT) };
                let soru = self.cikis(id, &n, false).unwrap_or_default().into_owned();
                return self.baslat(tur, sistem, soru, Some(id), Vec::new(), n.metin);
            }
            ("sor", _) if self.kat == COP => self.hata = Some("Çöpte :sor çalışmaz · önce #Tümü".into()),
            ("sor", _) if !arg.is_empty() => return self.sor(arg),
            ("sor", _) => self.hata = Some("Soruyu yaz: :sor teslim tarihi neydi?".into()),
            ("sil" | "getir" | "duzenle" | "kopyala" | "sabitle" | "hatirlat" | "listele" | "duzelt", None) => {
                self.hata = Some("Burada not yok".into());
            }
            ("geri", _) => {
                let g = std::mem::take(&mut self.geri);
                // Varsayılanın notları geri almayla başka tek bir kategoriye döndüyse (`:ad` geri alındı) varsayılan
                // da onlarla gider.
                let v = self.defter.as_ref().ok().and_then(|d| d.varsayilan()).map(str::to_owned);
                let onceki: Vec<i64> = match (&self.defter, &v) {
                    (Ok(d), Some(v)) => d.notlar.iter().filter(|(_, n)| &n.kat == v).map(|(i, _)| *i).collect(),
                    _ => Vec::new(),
                };
                if !self.kaydet(g.clone(), false) {
                    self.geri = g;
                } else if let (Some(v), Ok(d)) = (v, &self.defter) {
                    let katlar: HashSet<String> =
                        onceki.iter().filter_map(|i| d.notlar.get(i)).map(|n| n.kat.clone()).collect();
                    if let (1, Some(k)) = (katlar.len(), katlar.iter().next().filter(|k| **k != v).cloned()) {
                        self.kat_duzeni(|d, a| d.varsayilan_koy(&k, a));
                    }
                }
            }
            ("cop", _) => self.kat_gec(COP),
            ("bosalt", _) => match self.defter.as_mut().map(Defter::bosalt) {
                Ok(Some(is)) => {
                    // Geri alma ve zaman makinesi kalıcı silinen notları geri getiremez.
                    (self.geri, self.zaman, self.zil_gerek) = (Vec::new(), None, true);
                    self.etkiler.push(Etki::Arka(is));
                    self.ileti =
                        Some("Çöp boşaltıldı · otomatik yedeklerde (yedekler/) en çok 7 gün daha durur".into());
                }
                Ok(None) => self.hata = Some("Çöp zaten boşaltılıyor".into()),
                Err(_) => {}
            },
            ("ad", _) if !arg.is_empty() && arg != COP && self.kat != COP && self.kat != TUMU => {
                let Ok(d) = &self.defter else { return };
                let k = d.notlar.iter().filter(|(_, n)| n.kat == self.kat);
                yaz = k.map(|(i, n)| (*i, Not { kat: arg.into(), ..n.clone() })).collect();
                yeni_ad = Some((std::mem::replace(&mut self.kat, arg.into()), arg.to_owned()));
            }
            ("simge" | "tasi", _) if self.kat == TUMU || self.kat == COP => {
                self.hata = Some("Önce bir kategoriye geç: #kategori".into());
            }
            ("simge", _) if !arg.is_empty() && !crate::simge_gecerli(arg) => {
                self.hata = Some("Simge boşluksuz tek bir emoji olmalı: :simge 🛒".into());
            }
            ("simge", _) => {
                let k = self.kat.clone();
                self.kat_duzeni(|d, a| d.simge_koy(&k, arg, a));
            }
            ("tasi", _) => match sade(arg).as_str() {
                "sol" | "sag" => {
                    let (k, sag) = (self.kat.clone(), sade(arg) == "sag");
                    let engel = self.defter.as_ref().is_ok_and(|d| d.varsayilan_engeli(&k, sag, &k));
                    if !self.kat_duzeni(|d, a| d.tasi(&k, sag, a)) {
                        self.hata = Some(if engel {
                            "Varsayılan kategori hep ilk sekmede".into()
                        } else {
                            format!("Zaten en {}", if sag { "sağda" } else { "solda" })
                        });
                    }
                }
                _ => self.hata = Some("Yönü yaz: :tasi sol | sag".into()),
            },
            ("katsil", _) if self.kat != TUMU => {
                let Ok(d) = &self.defter else { return };
                let k = d.notlar.iter().filter(|(_, n)| !n.silindi && n.kat == self.kat);
                yaz = k.map(|(i, n)| (*i, Not { silindi: true, ..n.clone() })).collect();
            }
            ("serit", _) => return self.serit_degis(),
            ("zaman", _) => match self.defter.as_ref().map(Defter::gecmis) {
                Ok(Ok(g)) => {
                    let n = g.len();
                    self.zaman = Some((g, n));
                }
                Ok(Err(e)) => self.hata = Some(format!("Geçmiş okunamadı: {e}")),
                Err(_) => {}
            },
            ("ayarlar", _) => return self.ayar_ac(),
            ("tema", _) => self.tema_zorla = Some(!self.koyu()),
            ("disa-aktar", _) => self.disa_aktar(),
            ("yedekle", _) => return self.yedekle(arg),
            ("pano", _) => return self.etkiler.push(Etki::PanoOku),
            _ => {}
        }
        if (yaz.is_empty() || self.yaz(yaz))
            && let Some((eski, yeni)) = yeni_ad
        {
            self.kat_duzeni(|d, _| d.ad_degis(&eski, &yeni));
        }
    }

    /// Kategori sırası ya da simgesi değiştiyse `kategoriler.txt` arkada, atomik yazılır (sıralı kuyruk).
    fn kat_duzeni(&mut self, degistir: impl FnOnce(&mut Defter, &str) -> bool) -> bool {
        let Ok(d) = &mut self.defter else { return false };
        if !degistir(d, &self.kat) {
            return false;
        }
        let b = d.duzen_bayt(&self.kat);
        self.etkiler.push(Etki::Arka(Arka::Yaz(self.dizin.join(crate::KAT_DOSYASI), b)));
        true
    }

    /// Sekmenin sağ tık menüsü: önce o kategoriye geçilir (geçilemezse hiçbir şey yapılmaz), sonra işlem uygulanır.
    fn kat_islem(&mut self, k: &str, i: KatIslem) {
        if k == COP || k == TUMU {
            return;
        }
        if self.kat != k {
            self.kat_gec(k);
            if self.kat != k {
                return;
            }
        }
        match i {
            KatIslem::Ad | KatIslem::Simge => {
                // Yazılmakta olan not ya da düzenlenen not ezilmez.
                let g = self.girdi();
                if self.duzen.is_some() || !(g.is_empty() || g.starts_with([':', '#', '?'])) {
                    self.hata = Some("Yazma satırı dolu · önce göndermek ya da silmek gerek".into());
                    return;
                }
                if i == KatIslem::Ad {
                    self.doldur(&format!(":ad {k}"));
                } else {
                    self.doldur(":simge ");
                }
                self.etkiler.push(Etki::Odak);
                if i == KatIslem::Simge {
                    self.etkiler.push(Etki::Palet);
                }
            }
            KatIslem::Varsayilan => {
                let k = k.to_owned();
                let kaldir = self.defter.as_ref().is_ok_and(|d| d.varsayilan() == Some(k.as_str()));
                self.kat_duzeni(|d, a| if kaldir { d.varsayilan_kaldir() } else { d.varsayilan_koy(&k, a) });
            }
            KatIslem::Sol => self.komut("tasi", "sol"),
            KatIslem::Sag => self.komut("tasi", "sag"),
            KatIslem::Sil => {
                let sayi =
                    self.defter.as_ref().map_or(0, |d| d.notlar.values().filter(|n| !n.silindi && n.kat == k).count());
                if sayi == 0 {
                    self.hata = Some("Bu kategoride not yok".into());
                    return;
                }
                self.komut("katsil", "");
                if self.hata.is_none() {
                    self.ileti = Some(format!("{sayi} not çöpe atıldı · :geri ile geri al"));
                }
            }
        }
    }

    /// Bütün notlar tek Markdown dosyasına, kategori kategori. Kilitli gizli not yazılmaz, gizli satırlar maskelidir;
    /// aynı adda dosya varsa ezilmez, yanına numaralı ad alır.
    fn disa_aktar(&mut self) {
        let Ok(d) = &self.defter else { return };
        let mut bolum: HashMap<&str, String> = HashMap::new();
        for (id, n) in d.notlar.iter().filter(|(_, n)| !n.silindi) {
            let Some(t) = self.cikis(*id, n, false) else { continue };
            let s = bolum.entry(&n.kat).or_default();
            *s +=
                &format!("- {}  \n  _{}{}_\n", t.replace('\n', "\n  "), an(*id), if n.sabit { " · sabit" } else { "" });
        }
        let mut md = String::from("# Not Sohbeti\n");
        for (k, _) in d.kategoriler(TUMU) {
            if let Some(s) = bolum.get(k.as_str()) {
                md += &format!("\n## {k}\n\n{s}");
            }
        }
        let (klasor, ad, ileti) = (self.disa.clone(), "Not Sohbeti".into(), ("Kaydedildi", "Kaydedilemedi"));
        self.etkiler.push(Etki::Arka(Arka::Yeni { klasor, ad, uzanti: "md", icerik: md.into_bytes(), ileti }));
    }

    // ------------------------------------------------------------ Yapay zekâ

    fn baslat(&mut self, tur: Tur, sistem: &str, soru: String, hedef: Option<i64>, kaynaklar: Vec<i64>, ilk: String) {
        let Some((s, m)) = self.zeka.etkin() else {
            self.hata = Some("Yapay zekâ kapalı · :ayarlar ile bir model seç".into());
            return;
        };
        let model = m.to_owned();
        self.iptal();
        self.kol = zeka::Kol::default();
        let kol = self.kol.clone();
        self.etkiler.push(Etki::Ai { saglayici: s, model: model.clone(), sistem: sistem.into(), soru, kol });
        let metin = String::new();
        self.is_ =
            Some(Is { tur, kaynak: s, model, metin, bitti: false, hata: None, hedef, kaynaklar, ilk, ozet: false });
    }

    fn iptal(&mut self) {
        self.etkiler.push(Etki::Iptal(self.kol.clone()));
    }

    /// Doğal dille arama: modele yalnız sorgu gider (gizli değeri maskeli), notlar gitmez. Model sorguyu sözcüklere
    /// çevirir; tarih aralığı yerelde çözülür.
    fn anlamsal(&mut self, g: &str) {
        if self.zeka.etkin().is_none() {
            self.hata = Some("Anlamsal arama için yapay zekâyı aç · :ayarlar".into());
            return;
        }
        let soru = format!("Sorgu: {}", parca::maskele(&g[1..], |_| false));
        self.baslat(Tur::Anlamsal, ANLAMSAL, soru, None, Vec::new(), g.to_owned());
    }

    /// `:sor` istemi: soruyla eşleşen en çok 12 not, maskeli. Bulutta eşleşme yoksa hiçbir not gönderilmez (`None`);
    /// yerelde son 12 not denenir.
    fn sor_istemi(&self, soru: &str, yerel: bool) -> Option<(String, Vec<i64>)> {
        let d = self.defter.as_ref().ok()?;
        let sozler: Vec<String> =
            sade(soru).split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= 3).map(kok).collect();
        let hepsi = self.kat == TUMU;
        let kapsam: Vec<(i64, &Not, Cow<str>)> = d
            .notlar
            .iter()
            .filter(|(_, n)| !n.silindi && (hepsi || n.kat == self.kat))
            .filter_map(|(i, n)| Some((*i, n, self.cikis(*i, n, false)?)))
            .collect();
        let mut puan: Vec<(usize, usize)> = (0..kapsam.len())
            .map(|k| (sozler.iter().filter(|w| sade(&kapsam[k].2).contains(w.as_str())).count(), k))
            .filter(|x| x.0 > 0)
            .collect();
        if puan.is_empty() && yerel {
            puan = (kapsam.len().saturating_sub(12)..kapsam.len()).map(|k| (0, k)).collect();
        }
        if puan.is_empty() {
            return None;
        }
        puan.sort_by(|a, b| b.cmp(a));
        puan.truncate(12);
        puan.sort_by_key(|x| x.1);
        let bugun = parca::simdi().date();
        let mut metin = format!("Bugün: {}\nNotlar:\n", parca::tarih(&parca::simdi()));
        for (k, (_, j)) in puan.iter().enumerate() {
            let (id, n, t) = &kapsam[*j];
            metin += &format!("[{}] ({}, #{}) {t}\n", k + 1, parca::gun(*id, bugun), n.kat);
        }
        metin += &format!("\nSoru: {}", parca::maskele(soru, |_| false));
        Some((metin, puan.iter().map(|x| kapsam[x.1].0).collect()))
    }

    fn sor(&mut self, soru: &str) {
        let yerel = self.zeka.etkin().is_none_or(|(s, _)| s.yerel());
        match self.sor_istemi(soru, yerel) {
            Some((metin, kaynaklar)) => self.baslat(Tur::Sor, SOR, metin, None, kaynaklar, soru.to_owned()),
            None => self.hata = Some("Soruyla eşleşen not yok; buluta not gönderilmedi · başka sözcükle sor".into()),
        }
    }

    /// Yeni not yazılınca kategori ve hatırlatma önerisi (ayarlarda açılır); yalnız yerel modelde (notlar Mac'ten çıkmaz). Gizli not ya da
    /// gizli satırlı not modele gitmez; kategori listesi gizli kategorileri anmaz.
    fn oneri_iste(&mut self, id: i64) {
        let (Some((s, _)), None, Some(n), Ok(d)) = (self.zeka.etkin(), &self.is_, self.not_ref(id), &self.defter)
        else {
            return;
        };
        if !self.zeka.oneri || !s.yerel() || n.metin.chars().count() < 12 || self.korunur(id, n) {
            return;
        }
        let katlar: Vec<String> =
            d.kategoriler(TUMU).into_iter().map(|k| k.0).filter(|k| k != COP && !sade(k).contains("gizli")).collect();
        let soru =
            format!("Bugün: {}\nKategoriler: {}\nNot: {}", parca::tarih(&parca::simdi()), katlar.join(", "), n.metin);
        let ilk = n.metin.clone();
        self.baslat(Tur::Oneri, ONERI, soru, Some(id), Vec::new(), ilk);
    }

    fn ai_bitti(&mut self, r: Result<String, String>) {
        let Some(mut i) = self.is_.take() else { return };
        i.bitti = true;
        let t = match r {
            Ok(t) => zeka::dusunmesiz(&t),
            Err(e) => {
                match i.tur {
                    Tur::Oneri => {}
                    Tur::Anlamsal => self.hata = Some(format!("Anlamsal arama olmadı: {e}")),
                    _ => self.is_ = Some(Is { hata: Some(e), ..i }),
                }
                return;
            }
        };
        match i.tur {
            // Sorgu bu arada değiştiyse sonuç atılır. Anlamsal sonuç listede görünür; kart yerine gizlilik şeridi kalır.
            Tur::Anlamsal if i.ilk == self.girdi() => {
                let j = zeka::json_icinden(&t).unwrap_or_default();
                let donem = parca::donem(&i.ilk, &parca::simdi());
                let mut kelimeler: Vec<String> = j["kelimeler"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(zeka::Json::as_str)
                    .flat_map(|k| sade(k).split_whitespace().map(str::to_owned).collect::<Vec<_>>())
                    .filter(|w| w.chars().count() >= 3 && !parca::tarih_sozu(w))
                    .map(|w| kok(&w))
                    .collect();
                kelimeler.sort();
                kelimeler.dedup();
                let (bas, son) = (donem.map(|d| d.0), donem.map(|d| d.1));
                self.anlam = Some(Anlam { sorgu: i.ilk.clone(), kelimeler, bas, son });
                self.is_ = Some(i);
            }
            Tur::Anlamsal => {}
            Tur::Oneri => {
                let j = zeka::json_icinden(&t).unwrap_or_default();
                let (id, simdi) = (i.hedef.unwrap_or_default(), parca::simdi());
                // Not istekten beri değiştiyse öneri atılır.
                let n = self.not_ref(id).filter(|n| n.metin == i.ilk);
                let kat = j["kategori"]
                    .as_str()
                    .map(str::to_owned)
                    .filter(|k| !k.is_empty() && n.is_some_and(|n| sade(&n.kat) != sade(k)));
                // "2026-12-12 14:30" → "2026.12.12 14:30": tarih yerel çözücüyle okunur, bozuk saat atılır.
                let hatirlat = j["hatirlat"]
                    .as_str()
                    .and_then(|s| parca::zaman_coz(&s.replace('-', "."), &simdi))
                    .filter(|t| *t > simdi.timestamp().as_millisecond());
                if let Some(kaynak) = n.cloned().filter(|_| kat.is_some() || hatirlat.is_some()) {
                    self.oneri = Some(Onerim { id, kaynak, kat, hatirlat });
                }
            }
            _ => self.is_ = Some(Is { metin: t, ..i }),
        }
    }

    fn duzelt_parca(&self) -> (String, String) {
        let t = self.is_.as_ref().map_or("", |i| i.metin.as_str());
        // Küçük modeller "**Düzeltilmiş not:**" gibi başlık ekleyebiliyor: atılır.
        let temiz: Vec<&str> = t
            .lines()
            .filter(|l| {
                let l = l.trim();
                !(l.starts_with("**") && l.trim_end_matches('*').ends_with(':'))
            })
            .collect();
        let temiz = temiz.join("\n");
        let bolum: Vec<&str> = temiz.split("===").map(str::trim).filter(|x| !x.is_empty()).collect();
        let ilk = bolum.first().copied().unwrap_or_default();
        let son = if bolum.len() > 1 { bolum.last().copied().unwrap_or_default() } else { "" };
        (ilk.trim_matches('*').trim().to_owned(), son.trim_matches('*').trim().to_owned())
    }

    fn liste_metni(&self) -> String {
        let t = self.is_.as_ref().map_or("", |i| i.metin.as_str());
        let mut o = Vec::new();
        for l in t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("```")) {
            let m = l.trim_start_matches(['-', '*', '•']).trim_start();
            let m = m.strip_prefix("[ ]").or_else(|| m.strip_prefix("[x]")).unwrap_or(m).trim();
            let sirali =
                l.split_once(['.', ')']).is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
            let madde = (l.starts_with(['-', '•']) || l.starts_with("* ") || sirali) && !m.is_empty();
            if !madde && o.len() > 1 {
                break; // liste bitti; ardından gelen açıklama alınmaz
            }
            if madde {
                let m = if sirali { l.split_once(['.', ')']).map_or(m, |x| x.1.trim()) } else { m };
                o.push(format!("- [ ] {}", m.trim_matches('*').trim()));
            } else if o.is_empty() {
                // Yalnız ilk düz satır başlık olur; "Başlık:" gibi etiketler ve açıklamalar atılır.
                let b = l.trim_matches('*').trim();
                let b =
                    b.split_once(':').filter(|(a, r)| !r.trim().is_empty() && a.len() < 30).map_or(b, |x| x.1.trim());
                o.push(b.trim_end_matches(':').to_owned());
            }
        }
        o.join("\n")
    }

    fn ayar_ac(&mut self) {
        let bulut = self.zeka.bulut;
        // Yapay zekâ kapalıyken yerel sunuculara bağlanılmaz (Yenile ile istenir); Apple modeli cihazdadır, hep bakılır.
        let bak = |s: &Saglayici| self.zeka.acik || *s == Saglayici::Apple;
        let durum = |s: &Saglayici| {
            if bak(s) { Durum::Bakiliyor } else { Durum::Hata("Aranmadı (yapay zekâ kapalı)".into()) }
        };
        let e = AyarEkran {
            yerel: Saglayici::YEREL.iter().map(|s| (*s, durum(s))).collect(),
            bulut: Durum::Hazir(zeka::onbellek_oku(&self.dizin, bulut).unwrap_or_default()),
            anahtar: String::new(),
            anahtar_var: false,
            suzgec: String::new(),
            hata: None,
        };
        self.etkiler.push(Etki::Arka(Arka::AnahtarBak(bulut)));
        self.etkiler.extend(Saglayici::YEREL.iter().filter(|s| bak(s)).map(|s| Etki::Modeller(*s, false)));
        self.ayar = Some(e);
    }

    fn ayar(&mut self, a: Ayar) {
        if let Ayar::Ac = a {
            return self.ayar_ac();
        }
        // Silinen anahtarın modeli seçiliyse seçim düşer (ayarlar o arada kapansa da).
        if let Ayar::AnahtarSilindi(s, Ok(())) = &a
            && self.zeka.secim.as_ref().is_some_and(|x| x.0 == *s)
        {
            (self.zeka.secim, self.zeka.acik) = (None, false);
            self.ayar_yaz();
        }
        let Some(e) = &mut self.ayar else { return };
        e.hata = None;
        let kaydet = matches!(a, Ayar::Acik(_) | Ayar::Oneri(_) | Ayar::Bulut(_) | Ayar::Sec(..));
        let bulut = self.zeka.bulut;
        match a {
            Ayar::Ac => {}
            Ayar::Kapat => {
                self.ayar = None;
                self.etkiler.extend([Etki::AnahtarTemizle, Etki::Odak]);
                return;
            }
            Ayar::Acik(b) => {
                if b && self.zeka.secim.is_none() {
                    e.hata = Some("Önce bir model seç".into());
                } else {
                    self.zeka.acik = b;
                }
                if !b && self.is_.take().is_some() {
                    self.etkiler.push(Etki::Iptal(self.kol.clone()));
                }
            }
            Ayar::Oneri(b) => self.zeka.oneri = b,
            Ayar::Bulut(s) => {
                self.zeka.bulut = s;
                e.bulut = Durum::Hazir(zeka::onbellek_oku(&self.dizin, s).unwrap_or_default());
                (e.anahtar, e.anahtar_var) = (String::new(), false);
                self.etkiler.extend([Etki::AnahtarTemizle, Etki::Arka(Arka::AnahtarBak(s))]);
            }
            Ayar::Anahtar(k) => e.anahtar = k,
            // Anahtar alanı hemen boşalır; sonuç gelince ekran güncellenir.
            Ayar::AnahtarKaydet => {
                let k = Sir(std::mem::take(&mut e.anahtar));
                self.etkiler.extend([Etki::AnahtarTemizle, Etki::Arka(Arka::AnahtarKaydet(bulut, k))]);
            }
            Ayar::AnahtarSil => self.etkiler.push(Etki::Arka(Arka::AnahtarSil(bulut))),
            Ayar::AnahtarVar(s, _) | Ayar::AnahtarKaydedildi(s, _) | Ayar::AnahtarSilindi(s, _) if s != bulut => {}
            Ayar::AnahtarVar(_, r) => match r {
                Ok(v) => e.anahtar_var = v,
                Err(h) => (e.anahtar_var, e.hata) = (false, Some(h)),
            },
            Ayar::AnahtarKaydedildi(s, r) => match r {
                Ok(()) => {
                    e.anahtar_var = true;
                    return self.ayar(Ayar::Getir(s));
                }
                Err(h) => e.hata = Some(h),
            },
            Ayar::AnahtarSilindi(_, r) => match r {
                Ok(()) => e.anahtar_var = false,
                Err(h) => e.hata = Some(h),
            },
            Ayar::Suzgec(s) => e.suzgec = s,
            // Anahtarsız bulutta istek çıkmaz (düğme soluk görünse de tıklanabilir).
            Ayar::Getir(s) if !e.getir(s) => e.hata = Some("Önce API anahtarını kaydet".into()),
            Ayar::Getir(s) => {
                if s.yerel() {
                    if let Some(x) = e.yerel.iter_mut().find(|x| x.0 == s) {
                        x.1 = Durum::Bakiliyor;
                    }
                } else {
                    e.bulut = Durum::Bakiliyor;
                }
                self.etkiler.push(Etki::Modeller(s, true));
            }
            Ayar::Modeller(s, r) => {
                if let Ok(m) = &r
                    && !s.yerel()
                {
                    let (y, b) = zeka::onbellek(&self.dizin, s, m);
                    self.etkiler.push(Etki::Arka(Arka::Yaz(y, b)));
                }
                let d = match r {
                    Ok(m) => Durum::Hazir(m),
                    Err(h) => Durum::Hata(h),
                };
                if s.yerel() {
                    if let Some(x) = e.yerel.iter_mut().find(|x| x.0 == s) {
                        x.1 = d;
                    }
                } else if s == bulut {
                    e.bulut = d;
                }
            }
            Ayar::Sec(s, m) => {
                self.zeka.secim = Some((s, m));
                self.zeka.acik = true;
            }
        }
        if kaydet {
            self.ayar_yaz();
        }
    }

    /// `zeka.txt` yalnız içeriği değişince arkada, atomik yazılır.
    fn ayar_yaz(&mut self) {
        let m = self.zeka.metin();
        if m != self.zeka_son {
            self.etkiler.push(Etki::Arka(Arka::Yaz(self.dizin.join("zeka.txt"), m.clone().into_bytes())));
            self.zeka_son = m;
        }
    }

    /// Pencereyi hep üstte duran, çerçevesiz ince şeride indirir ya da geri açar.
    fn serit_degis(&mut self) {
        self.serit = !self.serit;
        self.etkiler.push(Etki::Serit(self.serit));
    }

    /// Zamanlayıcının kurulacağı an: en yakın hatırlatma; zil kaydı yazılamadıysa erteleme bitene kadar beklenir.
    fn siradaki_zil(&self) -> Option<i64> {
        let d = self.defter.as_ref().ok()?;
        d.notlar.values().filter(|n| !n.silindi).filter_map(|n| n.hatirlat).min().map(|h| h.max(self.zil_ertele))
    }

    /// En yakın üç hatırlatma: "Yarın 09:00 · not başı".
    fn menu_satirlari(&self) -> Vec<String> {
        let Ok(d) = &self.defter else { return Vec::new() };
        let mut v: Vec<(i64, i64, &Not)> =
            d.notlar.iter().filter(|(_, n)| !n.silindi).filter_map(|(i, n)| Some((n.hatirlat?, *i, n))).collect();
        v.sort_by_key(|x| x.0);
        let simdi = parca::simdi();
        v.into_iter()
            .take(3)
            .map(|(h, i, n)| format!("{} · {}", parca::ne_zaman(h, &simdi), self.onizleme(i, n, 40)))
            .collect()
    }

    /// Menü ve zamanlayıcı yalnız notlar değişince (ya da zil çalınca) yeniden hesaplanır; boşta iş yok.
    fn zil_kontrol(&mut self) {
        if !std::mem::take(&mut self.zil_gerek) {
            return;
        }
        let m = self.menu_satirlari();
        if m != self.menu_son {
            self.menu_son = m.clone();
            self.etkiler.push(Etki::Menu(m));
        }
        let s = self.siradaki_zil();
        if s != self.zil_an {
            self.zil_an = s;
            self.etkiler.push(Etki::Zil(s));
        }
    }

    /// `#` ya da `:` yazılıyorsa öneri kutusunun kipi (not düzenlenirken yok).
    fn kip(&self) -> Option<char> {
        self.girdi().chars().next().filter(|c| matches!(c, '#' | ':') && self.duzen.is_none())
    }

    /// Yazma kutusundaki özel tuşlar. `None`: kutu tuşu kendisi işler (Shift+Enter alt satır, oklar imleç).
    pub fn tus(&mut self, t: Tus) -> Option<Vec<Etki>> {
        let kip = self.kip();
        let m = match (t, kip) {
            (Tus::Enter, _) => M::Gonder,
            (Tus::Esc, _) => M::Kac,
            (Tus::Tab, _) => M::Tamamla,
            (Tus::Asagi, Some(_)) | (Tus::Sag, Some('#')) => M::Oneri(1),
            (Tus::Yukari, Some(_)) | (Tus::Sol, Some('#')) => M::Oneri(-1),
            _ => return None,
        };
        Some(self.guncelle(m))
    }

    pub fn guncelle(&mut self, m: M) -> Vec<Etki> {
        self.isle(m);
        self.bayat_temizle();
        self.zil_kontrol();
        std::mem::take(&mut self.etkiler)
    }

    /// Başsız kullanım (testler, örnekler): Anahtar Zinciri dışındaki arka işleri hemen, sırayla yürütür; kalan etkileri
    /// döndürür.
    pub fn arkayi_yurut(&mut self, etkiler: Vec<Etki>) -> Vec<Etki> {
        let mut kalan = Vec::new();
        for e in etkiler {
            match e {
                Etki::Arka(a) if !matches!(a, Arka::AnahtarBak(_) | Arka::AnahtarKaydet(..) | Arka::AnahtarSil(_)) => {
                    let m = self.guncelle(yurut(a));
                    kalan.extend(self.arkayi_yurut(m));
                }
                e => kalan.push(e),
            }
        }
        kalan
    }

    fn isle(&mut self, m: M) {
        match m {
            M::Yaz(s) => {
                if s != self.taslak {
                    self.taslak = s;
                    let gizli_kat = sade(&self.yazilan_kat()).contains("gizli");
                    self.taslak_gizli = !self.girdi().is_empty() && (self.taslak_gizli || gizli_kat);
                    // Yalnız "#" yazılınca imleç bulunulan kategoride başlar.
                    let o = self.oneriler();
                    self.imlec =
                        if self.girdi() == "#" { o.iter().position(|x| x.0 == self.kat).unwrap_or(0) } else { 0 };
                    self.ileti = None;
                    self.hata = None;
                }
            }
            M::Oneri(d) => {
                let n = self.oneriler().len().max(1);
                self.imlec = (self.imlec.min(n - 1) as isize + d).rem_euclid(n as isize) as usize;
            }
            M::OneriSec(i) => {
                self.imlec = i;
                self.gonder();
            }
            M::KatNo(i) => {
                if let Some((k, _)) = self.sekmeler().into_iter().nth(i) {
                    self.isle(M::Sekme(k));
                }
            }
            M::Sekme(k) => {
                self.kat_gec(k);
                self.etkiler.push(Etki::Odak);
            }
            M::KatIslem(k, i) => self.kat_islem(&k, i),
            M::Git(id) => {
                if let Some(n) = self.not_(id) {
                    if self.kat != TUMU {
                        self.kat_gec(n.kat);
                    }
                    self.secili = Some(id);
                    // Yazılmakta olan not korunur; arama ya da komut yazılıyorsa silinir ki not listede görünsün.
                    if self.duzen.is_none() && self.girdi().starts_with(['?', '#', ':']) {
                        self.doldur("");
                    }
                }
            }
            M::Tema(koyu) => self.koyu = koyu,
            M::Gonder => self.gonder(),
            M::Tamamla => {
                if self.girdi().is_empty() && self.oneri.is_some() {
                    return self.isle(M::OneriUygula(true, true));
                }
                if let Some(v) = self.secilen().filter(|_| self.kip().is_some()) {
                    self.doldur(&v);
                }
            }
            M::Kac if self.ayar.is_some() => self.ayar(Ayar::Kapat),
            M::Kac if self.is_.is_some() => {
                self.iptal();
                self.is_ = None;
            }
            M::Kac if self.oneri.is_some() && self.girdi().is_empty() => self.oneri = None,
            M::Kac if !self.girdi().is_empty() || self.duzen.is_some() || self.secili.is_some() => {
                self.doldur("");
                self.duzen = None;
                self.secili = None;
            }
            M::Kac if self.zaman.is_some() => self.zaman = None,
            M::Kac if self.kat == COP => self.kat_gec("Notlar"),
            M::Kac | M::KacanOkundu if !self.kacan.is_empty() => self.kacan.clear(),
            M::KacanOkundu => {}
            M::Kac | M::Serit => self.serit_degis(),
            M::Sec(id) => {
                self.secili = (self.secili != Some(id)).then_some(id);
                self.etkiler.push(Etki::Odak);
            }
            M::DahaEski => self.sinir += SAYFA,
            M::Sar(a) => {
                if let Some((_, adim)) = &mut self.zaman {
                    *adim = a as usize;
                }
            }
            M::Dondur(id) => {
                let eski = self.zaman.as_ref().and_then(|(g, a)| g[..*a].iter().rfind(|x| x.0 == id).cloned());
                if let Some((id, n)) = eski.filter(|(_, n)| self.not_ref(id) != Some(n)) {
                    self.yaz(vec![(id, Not { silindi: false, ..n })]);
                }
            }
            M::Isaret(id, no) => {
                self.degistir(id, |n| n.metin = parca::isaretle(&n.metin, no));
            }
            M::Devami(id) => {
                if !self.acik_notlar.remove(&id) {
                    self.acik_notlar.insert(id);
                }
            }
            M::Goster(id, no) => {
                // Göstermek kimlik ister; gizlemek istemez. Notun kilidi kapanınca satır izinleri ve açık düzenlemesi de
                // kilitlenir.
                if !self.goster.remove(&(id, no)) {
                    self.kimlik_sor(id, no);
                } else if no == GIZLI_NOT {
                    self.goster.retain(|g| g.0 != id);
                    if self.duzen == Some(id) {
                        self.taslak_kilitle();
                    }
                }
            }
            M::Dogrulandi(id, no, ok) => {
                // Yalnız sorulan soru yanıtlanır: geç, tekrar ya da başka kimlikle gelen sonuç yok sayılır.
                if self.dogrula.take_if(|d| *d == (id, no)).is_none() {
                    return;
                }
                match (no, ok) {
                    (YEDEK, true) => {
                        if let Some(k) = self.yedek_bekle.take() {
                            self.yedek_yaz(&k);
                        }
                    }
                    (TASLAK, true) => {
                        if let Some((d, t)) = self.kilitli.take() {
                            self.duzen = d;
                            self.doldur(&t);
                            self.taslak_gizli = true;
                        }
                    }
                    (YEDEK, false) => {
                        self.yedek_bekle = None;
                        self.hata = Some("Kimlik doğrulanamadı; yedek alınmadı".into());
                    }
                    (_, true) => {
                        self.goster.insert((id, no));
                    }
                    (_, false) => self.hata = Some("Kimlik doğrulanamadı".into()),
                }
            }
            M::Kopya(s) if s.is_empty() => {}
            M::Kopya(s) => {
                self.ileti = Some("Kopyalandı".into());
                self.etkiler.push(Etki::Kopya(s));
            }
            M::Ac(u) => {
                if u.starts_with("https://") || u.starts_with("http://") {
                    self.etkiler.push(Etki::Ac(u));
                }
            }
            M::Zil => {
                // Zamanlayıcı erken uyandıysa da yeniden kurulur.
                (self.zil_gerek, self.zil_an) = (true, None);
                let simdi = Timestamp::now().as_millisecond() + 500;
                if simdi < self.zil_ertele {
                    return;
                }
                let gelen: Vec<(i64, Not)> = self.defter.as_ref().map_or_else(
                    |_| Vec::new(),
                    |d| {
                        let v = d.notlar.iter().filter(|(_, n)| !n.silindi && n.hatirlat.is_some_and(|h| h <= simdi));
                        v.map(|(i, n)| (*i, n.clone())).collect()
                    },
                );
                for (i, n) in &gelen {
                    let baslik = if n.gizli_mi() { "Not Sohbeti".into() } else { format!("Not Sohbeti · #{}", n.kat) };
                    self.etkiler.push(Etki::Bildir(baslik, self.onizleme(*i, n, 120)));
                    // Uygulama kapalıyken ya da uykudayken geçen hatırlatma ayrıca uygulamada durur.
                    if let Some(h) = n.hatirlat.filter(|h| *h < simdi - 60_000) {
                        let z = parca::ne_zaman(h, &parca::simdi());
                        self.kacan.push(format!("⏰ {} · {z} · kaçırıldı", self.onizleme(*i, n, 80)));
                    }
                }
                // Uygulama öndeyken sistem bildirimi gösterilmez: aynı hatırlatma alt satırda da çıkar.
                if let Some((i, n)) = gelen.last() {
                    self.ileti = Some(format!("⏰ {}", self.onizleme(*i, n, 80)));
                }
                // Çalan hatırlatma silinir.
                let yaz: Vec<_> = gelen.into_iter().map(|(i, n)| (i, Not { hatirlat: None, ..n })).collect();
                // Zilin kaydı geri alma kaydını ezmez; yazılamazsa bir dakika sonra yeniden denenir.
                if !yaz.is_empty() && !self.kaydet(yaz, false) {
                    self.zil_ertele = simdi + 60_000;
                }
            }
            M::Ai(Ai::Parca(p)) => {
                if let Some(i) = &mut self.is_ {
                    i.metin += &p;
                }
            }
            M::Ai(Ai::Bitti(r)) => self.ai_bitti(r),
            M::AiSekme(ozet) => {
                if let Some(i) = &mut self.is_ {
                    i.ozet = ozet;
                }
            }
            M::AiUygula(yeni) => {
                let Some(i) = self.is_.as_ref().filter(|_| self.kart_gorunur()) else { return };
                let (tur, hedef) = (i.tur, i.hedef);
                // Not istekten sonra değiştiyse ya da gizli satır taşıyorsa (modele maskeli gitti) üzerine yazılmaz.
                if !yeni && !self.yerinde(i) {
                    self.hata = Some("Not değişti ya da gizli satır taşıyor · yeni not olarak ekle".into());
                    return;
                }
                let metin = match tur {
                    Tur::Listele => self.liste_metni(),
                    Tur::Duzelt => {
                        let (d, o) = self.duzelt_parca();
                        if i.ozet { o } else { d }
                    }
                    Tur::Sor => format!("Soru: {}\n{}", kisalt(&i.ilk, 200), i.metin),
                    _ => return,
                };
                if metin.trim().is_empty() {
                    return;
                }
                let tamam = match (yeni, hedef) {
                    (false, Some(id)) => self.degistir(id, |n| n.metin = metin),
                    _ => {
                        let kat = hedef.and_then(|h| self.not_(h)).map(|n| n.kat);
                        self.yeni_not(metin, kat).is_some()
                    }
                };
                if tamam {
                    self.is_ = None;
                }
            }
            M::OneriUygula(kat, zil) => {
                let gorunur = self.kart_gorunur();
                if let Some(o) = self.oneri.take_if(|_| gorunur) {
                    self.degistir(o.id, |n| {
                        if kat && let Some(k) = o.kat {
                            n.kat = k;
                        }
                        if zil && o.hatirlat.is_some() {
                            n.hatirlat = o.hatirlat;
                        }
                    });
                }
            }
            M::Ayar(a) => self.ayar(a),
            M::Kapat => {
                // Taslak kaydedilemezse ilk ⌘Q uyarır, ikincisi yine de çıkar.
                let uyarildi = self.hata.as_deref().is_some_and(|h| h.ends_with(CIK_UYARI));
                if self.taslak_kaydet() || uyarildi || self.defter.is_err() {
                    self.iptal();
                    self.etkiler.push(Etki::Cik);
                } else {
                    self.hata = Some(format!("{} · {CIK_UYARI}", self.hata.as_deref().unwrap_or("Kaydedilemedi")));
                }
            }
            M::Birak(yollar) => self.birak(&yollar),
            M::Pano(None) => self.hata = Some("Panoda metin yok".into()),
            M::Pano(Some(s)) => self.isle(M::MetinEkle(s)),
            M::MetinEkle(s) => {
                let s = s.trim();
                if s.is_empty() {
                    self.hata = Some("Eklenecek metin yok".into());
                } else if self.yeni_not(s.to_owned(), None).is_some() {
                    self.ileti = Some("Not eklendi".into());
                }
            }
            // Yazılamayan ayar bir sonraki değişiklikte yeniden yazılır.
            M::Okundu(r) => self.okundu(r),
            M::Bildirildi(metin, Err(e)) => self.kacan.push(format!("⏰ {metin} · {e}")),
            M::Bildirildi(_, Ok(())) => {}
            M::Disk(r) => {
                if let Err(e) = r {
                    self.zeka_son.clear();
                    self.hata = Some(format!("Diske yazılamadı: {e}"));
                }
            }
            M::Dosya((tamam, olmadi), r) => match r {
                Ok(y) => self.ileti = Some(format!("{tamam}: {}", y.display())),
                Err(e) => self.hata = Some(format!("{olmadi}: {e}")),
            },
            M::Bosaltildi(r) => {
                let Ok(d) = &mut self.defter else { return };
                match d.bosalt_bitir(r) {
                    Ok(()) => {
                        self.etkiler.extend(d.esitle_isi().map(Etki::Arka));
                        // Notu kalmayan varsayılan düzen dosyasından hemen düşer.
                        self.kat_duzeni(|_, _| true);
                    }
                    Err(e) => self.hata = Some(format!("Çöp boşaltılamadı: {e} · notlar çöpte duruyor")),
                }
            }
            M::PencereKapandi => {
                // Açılmış gizli içerik ve bekleyen kimlik sorusu pencereyle kapanır; yazılan not kaydedilir.
                (self.dogrula, self.yedek_bekle) = (None, None);
                self.goster.clear();
                self.taslak_kaydet();
            }
        }
    }

    /// Yapay zekâ kartı ve öneri görünüyor mu: şerit, zaman makinesi ve ayarlar onları gizler; gizli kart onaylanmaz.
    fn kart_gorunur(&self) -> bool {
        !self.serit && self.zaman.is_none() && self.ayar.is_none()
    }

    /// Kart ve öneri dayandıkları notla yaşar: not çöpe atılır, kalıcı silinir ya da gizlenirse kart düşer (iş sürüyorsa
    /// kesilir); öneri, not istekten sonra değiştiyse de düşer. Eski sonuç görünmez, uygulanmaz.
    fn bayat_temizle(&mut self) {
        let gecerli = |id: &i64| self.not_ref(*id).is_some_and(|n| !n.silindi && !n.gizli_mi());
        if self.is_.as_ref().is_some_and(|i| !i.hedef.iter().chain(&i.kaynaklar).all(gecerli)) {
            self.iptal();
            self.is_ = None;
        }
        if self.oneri.as_ref().is_some_and(|o| self.not_ref(o.id) != Some(&o.kaynak)) {
            self.oneri = None;
        }
    }

    /// Yapay zekâ sonucu hedef notun yerine yazılabilir mi: not duruyor, istekten beri değişmedi, modele eksiksiz gitti.
    fn yerinde(&self, i: &Is) -> bool {
        i.hedef.and_then(|h| Some((h, self.not_ref(h)?))).is_some_and(|(h, n)| n.metin == i.ilk && !self.korunur(h, n))
    }

    // ------------------------------------------------------------ Görünüm bilgisi

    /// `**kalın**` işaretleri çıkarılır; arama vurgusu gösterilen metinde aranır, aralıklar ona göredir.
    fn vurgulu(metin: &str, kelimeler: &[String]) -> gorunum::Vurgulu {
        let (metin, kalin) = parca::kalin_ayir(metin);
        let vurgu = araliklar(&metin, kelimeler).into_iter().map(|(a, b)| a..b).collect();
        gorunum::Vurgulu { metin, vurgu, kalin }
    }

    fn balon(&self, id: i64, n: &Not, vurgu: &[String], kat_goster: bool) -> gorunum::Balon {
        use gorunum::Satir;
        // Kilitli gizli not ayrıştırılmaz: tek satır kilit görünür. Açılınca gizli satırlar yine ayrı kilitlidir.
        let acik_metin = self.cikis(id, n, true);
        let parcalar = if acik_metin.is_some() { parca::coz(&n.metin) } else { Vec::new() };
        let (yapilan, toplam) = parca::say(&parcalar);
        let bicimli = parcalar.iter().any(|p| matches!(p, parca::Satir::Tablo(_) | parca::Satir::Baslik { .. }));
        let mut govde: Vec<Satir> = parcalar
            .into_iter()
            .enumerate()
            .map(|(k, p)| match p {
                parca::Satir::Duz(l) if k == 0 && toplam > 0 => Satir::Baslik(Self::vurgulu(l, &[])),
                parca::Satir::Duz(l) => Satir::Duz(Self::vurgulu(l, vurgu)),
                parca::Satir::Madde { yapildi, metin, no } => {
                    Satir::Madde { yapildi, metin: Self::vurgulu(metin, vurgu), no }
                }
                parca::Satir::Kod(k) => Satir::Kod(k),
                parca::Satir::Baglanti(u) => Satir::Baglanti(u.to_owned()),
                parca::Satir::Baslik { seviye, metin } => {
                    Satir::Bolum { seviye, metin: Self::vurgulu(metin, vurgu) }
                }
                parca::Satir::Imli { girinti, metin } => {
                    Satir::Imli { girinti, metin: Self::vurgulu(metin, vurgu) }
                }
                parca::Satir::Numarali { girinti, no, metin } => {
                    Satir::Numarali { girinti, no, metin: Self::vurgulu(metin, vurgu) }
                }
                parca::Satir::Alinti(m) => Satir::Alinti(Self::vurgulu(m, vurgu)),
                parca::Satir::Tablo(satirlar) => Satir::Tablo(
                    satirlar.iter().map(|s| s.iter().map(|h| Self::vurgulu(h, vurgu)).collect()).collect(),
                ),
                parca::Satir::Gizli { etiket, deger, no } => {
                    let acik = self.goster.contains(&(id, no));
                    Satir::Gizli {
                        etiket: etiket.to_owned(),
                        gosterilen: if acik { deger.to_owned() } else { parca::maske(deger) },
                        ham: if acik { deger.to_owned() } else { String::new() },
                        acik,
                        no,
                    }
                }
            })
            .collect();
        let kilitli = acik_metin.is_none();
        if n.gizli_mi() {
            // Kopyalanan metin ekrandaki açık metindir: kapalı gizli satırlar maskeli kalır.
            let ham = acik_metin.map(Cow::into_owned).unwrap_or_default();
            let gosterilen = if kilitli { "•".repeat(8) } else { "açık".into() };
            govde
                .insert(0, Satir::Gizli { etiket: "Gizli not".into(), gosterilen, ham, acik: !kilitli, no: GIZLI_NOT });
        }
        gorunum::Balon {
            id,
            secili: self.secili == Some(id),
            genis: !kilitli && (toplam > 0 || n.metin.contains("```") || n.metin.lines().count() > 3 || bicimli),
            yayil: gorunum::yayilir(&govde),
            katla: gorunum::Katlama::Yok,
            govde,
            sayac: (toplam > 0).then(|| format!("{yapilan}/{toplam} tamamlandı ·")),
            kat: (kat_goster || self.kat == TUMU).then(|| format!("#{} ·", n.kat)),
            zil: n.hatirlat.map(|h| parca::ne_zaman(h, &parca::simdi())),
            sabit: n.sabit,
            saat: parca::saat(id),
        }
    }

    /// Uzun notu keser: gövde `KATLA_SATIR` görünen satırdan uzunsa ilk parçalar kalır (bir parça bölünmez, ilki hep
    /// kalır). Seçili, düzenlenen, elle açılmış not ve eşleşmesi gizli kalacak kısımda olan not katlanmaz. Yalnız
    /// çizimi keser: sayaç, kopyalanan metin ve gizli değerler tam gövdeden gelir.
    fn katla(&self, b: &mut gorunum::Balon, vurgu: &[String]) {
        use gorunum::{Katlama, Satir, satir_olcusu};
        let toplam: usize = b.govde.iter().map(satir_olcusu).sum();
        if toplam <= KATLA_SATIR {
            return;
        }
        // `tutulan` kalan parçaların satır toplamı, `kalan` parça sayısıdır.
        let (mut tutulan, mut kalan) = (0, 0);
        for s in &b.govde {
            let o = satir_olcusu(s);
            if kalan > 0 && tutulan + o > KATLA_SATIR {
                break;
            }
            tutulan += o;
            kalan += 1;
        }
        let gizli = toplam - tutulan;
        if gizli == 0 {
            return;
        }
        let zorunlu_acik = self.secili == Some(b.id) || self.duzen == Some(b.id);
        if zorunlu_acik {
            return;
        }
        if self.acik_notlar.contains(&b.id) {
            b.katla = Katlama::Acik;
            return;
        }
        let eslesir = |v: &gorunum::Vurgulu| !v.vurgu.is_empty();
        let gizlide_eslesme = b.govde[kalan..].iter().any(|s| match s {
            Satir::Baslik(v)
            | Satir::Duz(v)
            | Satir::Madde { metin: v, .. }
            | Satir::Bolum { metin: v, .. }
            | Satir::Imli { metin: v, .. }
            | Satir::Numarali { metin: v, .. }
            | Satir::Alinti(v) => eslesir(v),
            Satir::Tablo(t) => t.iter().flatten().any(eslesir),
            Satir::Kod(k) | Satir::Baglanti(k) => !araliklar(k, vurgu).is_empty(),
            Satir::Gizli { etiket, .. } => !araliklar(etiket, vurgu).is_empty(),
        });
        if gizlide_eslesme {
            return;
        }
        b.govde.truncate(kalan);
        b.katla = Katlama::Katli(gizli);
    }

    fn rozet(&self) -> Option<gorunum::RozetG> {
        let (s, m) = self.zeka.etkin()?;
        let yer = if s.yerel() { "Yerel" } else { "Bulut" };
        let ad = if s == Saglayici::Apple { "Apple".to_owned() } else { kisalt(m, 26) };
        Some(gorunum::RozetG { yerel: s.yerel(), metin: format!("{yer} · {ad}") })
    }

    fn ai_karti(&self) -> Option<gorunum::AiKarti> {
        use gorunum::{AiDugme, AiGovde, ListeOgesi};
        let i = self.is_.as_ref().filter(|i| !matches!(i.tur, Tur::Anlamsal | Tur::Oneri))?;
        let (isaret, yer) = if i.kaynak.yerel() { ("●", "Yerel") } else { ("☁", "Bulut") };
        let ad = if i.kaynak == Saglayici::Apple { "Apple".into() } else { kisalt(&i.model, 30) };
        let ek = match i.tur {
            Tur::Listele => " · Liste önerisi",
            Tur::Duzelt => " · Düzeltme",
            _ => "",
        };
        let metin = zeka::dusunmesiz(&i.metin);
        let mut kaynaklar = Vec::new();
        let govde = if let Some(h) = &i.hata {
            AiGovde::Hata(h.clone())
        } else if metin.is_empty() {
            AiGovde::Dusunuyor("Düşünüyor… · Esc iptal".into())
        } else {
            match i.tur {
                Tur::Listele => {
                    let t = if i.bitti { self.liste_metni() } else { metin.clone() };
                    AiGovde::Liste(
                        parca::coz(&t)
                            .into_iter()
                            .map(|p| match p {
                                parca::Satir::Duz(l) => ListeOgesi::Baslik(l.to_owned()),
                                parca::Satir::Madde { metin: m, .. } | parca::Satir::Baglanti(m) => {
                                    ListeOgesi::Madde(m.to_owned())
                                }
                                parca::Satir::Kod(k) => ListeOgesi::Madde(k),
                                parca::Satir::Baslik { metin: m, .. } | parca::Satir::Alinti(m) => {
                                    ListeOgesi::Baslik(m.to_owned())
                                }
                                parca::Satir::Imli { metin: m, .. } | parca::Satir::Numarali { metin: m, .. } => {
                                    ListeOgesi::Madde(m.to_owned())
                                }
                                parca::Satir::Tablo(t) => ListeOgesi::Baslik(
                                    t.iter().map(|s| s.join(" | ")).collect::<Vec<_>>().join(" / "),
                                ),
                                parca::Satir::Gizli { etiket, .. } => ListeOgesi::Madde(format!("{etiket}: [gizli]")),
                            })
                            .collect(),
                    )
                }
                Tur::Duzelt => {
                    let (d, o) = if i.bitti { self.duzelt_parca() } else { (metin.clone(), String::new()) };
                    AiGovde::Metin(if i.ozet { o } else { d })
                }
                _ => {
                    if i.bitti && !i.kaynaklar.is_empty() {
                        let bugun = parca::simdi().date();
                        let mut anilan: Vec<usize> =
                            (1..=i.kaynaklar.len()).filter(|k| metin.contains(&format!("[{k}]"))).collect();
                        if anilan.is_empty() {
                            // Model numara vermediyse cevapla en az iki uzun sözcüğü paylaşan notlar.
                            let c = sade(&metin);
                            let ortak = |id: &i64| {
                                self.not_ref(*id).and_then(|n| self.cikis(*id, n, false)).is_some_and(|t| {
                                    let m = sade(&t);
                                    let w = m.split(|x: char| !x.is_alphanumeric()).filter(|w| w.chars().count() >= 4);
                                    w.map(kok).filter(|k| c.contains(k.as_str())).count() >= 2
                                })
                            };
                            anilan = (1..=i.kaynaklar.len()).filter(|k| ortak(&i.kaynaklar[k - 1])).collect();
                        }
                        kaynaklar = anilan
                            .into_iter()
                            .filter_map(|k| {
                                let id = *i.kaynaklar.get(k - 1)?;
                                let n = self.not_ref(id)?;
                                Some((id, format!("[{k}] {} · {}", parca::gun(id, bugun), self.onizleme(id, n, 22))))
                            })
                            .collect();
                    }
                    AiGovde::Metin(metin.clone())
                }
            }
        };
        let dugme = |e: &str, m: M, birincil| AiDugme { etiket: e.to_owned(), m, birincil };
        let mut dugmeler = Vec::new();
        // Not istekten beri değiştiyse ya da gizli satırı maskeli gittiyse sonuç yalnız yeni not olur.
        let yerinde = self.yerinde(i);
        if i.bitti && i.hata.is_none() {
            match i.tur {
                Tur::Listele | Tur::Duzelt => {
                    let ad = if i.tur == Tur::Listele { "Listeye çevir ↵" } else { "Notu güncelle" };
                    if yerinde {
                        dugmeler.push(dugme(ad, M::AiUygula(false), true));
                    }
                    dugmeler.push(dugme("Yeni not ekle", M::AiUygula(true), !yerinde));
                    dugmeler.push(dugme("Vazgeç", M::Kac, false));
                }
                _ => {
                    dugmeler.push(dugme("Kopyala", M::Kopya(metin.clone()), false));
                    dugmeler.push(dugme("Not olarak kaydet", M::AiUygula(true), false));
                }
            }
        }
        Some(gorunum::AiKarti {
            baslik: format!("{isaret} {yer} · {ad}{ek}"),
            sag: (i.tur == Tur::Sor).then(|| format!("{} nota dayanıyor", i.kaynaklar.len())),
            sekme: (i.tur == Tur::Duzelt).then_some(i.ozet),
            govde,
            kaynaklar,
            dugmeler,
            ipucu: (if i.bitti { "Esc kapat" } else { "Esc iptal" }).into(),
            sola: i.tur == Tur::Sor,
        })
    }

    fn oneri_seridi(&self) -> Option<gorunum::OneriSeridi> {
        let o = self.oneri.as_ref()?;
        let (s, _) = self.zeka.etkin()?;
        let ad = if s == Saglayici::Apple { "Apple".to_owned() } else { s.ad().to_owned() };
        Some(gorunum::OneriSeridi {
            baslik: format!("● Yerel · {ad} · Öneri:"),
            kat: o.kat.clone(),
            zil: o.hatirlat.map(|t| parca::ne_zaman(t, &parca::simdi())),
        })
    }

    /// Buluta ne gittiği: şerit ve zaman makinesi dahil her görünümde.
    fn gizlilik(&self) -> Option<String> {
        let i = self.is_.as_ref().filter(|i| !i.kaynak.yerel())?;
        let ne = match i.tur {
            Tur::Anlamsal => "Yalnız arama sorgusu gönderildi · notlar cihazda kaldı".to_owned(),
            Tur::Sor => {
                format!("Soruyla eşleşen {} not gönderildi · #gizli ve gizli satırlar hariç", i.kaynaklar.len())
            }
            _ => "Yalnız bu not gönderildi · gizli satırları maskeli, diğer notlar cihazda kaldı".to_owned(),
        };
        Some(format!("Bulut ({}) · {ne}", i.kaynak.ad()))
    }

    /// En çok 8 öneri; imleç sekizinciyi geçince pencere onunla kayar, seçili öğe hep görünür.
    fn oneri_kutusu(&self, kip: char) -> gorunum::OneriKutusu {
        let oneri = self.oneriler();
        let imlec = self.imlec.min(oneri.len().saturating_sub(1));
        let bas = imlec.saturating_sub(7);
        gorunum::OneriKutusu {
            kip,
            baslik: (if kip == '#' { "Kategoriler" } else { "Komutlar" }).into(),
            bas,
            ogeler: oneri
                .into_iter()
                .enumerate()
                .skip(bas)
                .take(8)
                .map(|(i, (ad, aciklama, _))| gorunum::OneriOgesi { ad, aciklama, on: i == imlec })
                .collect(),
            ipucu: "↑↓ seç · Enter uygula · Tab tamamla · Esc kapat".into(),
        }
    }

    /// Ekranın tamamı: ne gösterileceği burada belli olur, çizimi `ekran` yapar.
    pub fn gorunum(&self) -> Ekran {
        use gorunum::{Alt, Ana, Bant, Oge, SabitG, SagIpucu, SekmeG};
        let d = match &self.defter {
            Ok(d) => d,
            Err(e) => return Ekran::Hata(e.clone()),
        };
        if self.ayar.is_some() {
            return self.ayar_gorunumu();
        }
        let aranan = self.aranan();
        let akilli = self.akilli();
        let etiket = self.etiket_suzgeci();
        let liste = self.liste(aranan.as_deref());
        let g = self.girdi();
        let kip = self.kip();
        let toplam = d.notlar.values().filter(|n| !n.silindi).count();
        let sag = match (&aranan, self.anlam()) {
            (Some(_), Some(_)) => SagIpucu::Sayi { sayi: format!("Anlamsal · {} / {toplam}", liste.len()), ek: None },
            (Some(_), None) if akilli.is_some() || etiket.is_some() => {
                SagIpucu::Sayi { sayi: format!("{} / {toplam}", liste.len()), ek: None }
            }
            (Some(_), None) => SagIpucu::Sayi {
                sayi: format!("{} / {toplam}", liste.len()),
                ek: Some((if self.zeka.etkin().is_some() { "Enter: anlamsal" } else { "Esc" }).into()),
            },
            _ => SagIpucu::Kilavuz("?ara   #kategori   :komut".into()),
        };
        // Şerit ve zaman makinesinde bulut uyarısı ayrı şerit yerine alt satırda görünür.
        let gizlilik = self.gizlilik().filter(|_| self.serit || self.zaman.is_some());
        let alt = Alt {
            mesaj: self
                .hata
                .as_ref()
                .map(|h| (true, h.clone()))
                .or_else(|| self.ileti.as_ref().map(|i| (false, i.clone())))
                .or_else(|| self.duzen.map(|_| (false, "Not düzenleniyor · Enter kaydeder · Esc vazgeçer".into())))
                .or(gizlilik.map(|g| (false, g))),
            sag,
            arama: aranan.is_some(),
        };
        if self.serit {
            let son = liste.last().map_or_else(String::new, |(id, n)| self.onizleme(*id, n, 90));
            return Ekran::Serit { son, alt };
        }
        if let Some((gec, adim)) = &self.zaman {
            return Ekran::Zaman(Box::new(self.zaman_gorunumu(gec, *adim, alt)));
        }
        let kat = self.gorunen_kat();
        let cop = aranan.is_none() && kat == COP;
        let varsayilan = self.defter.as_ref().ok().and_then(|d| d.varsayilan()).map(str::to_owned);
        let mut sekmeler = vec![SekmeG {
            ad: TUMU.into(),
            simge: String::new(),
            sayi: None,
            secili: kat == TUMU,
            varsayilan: false,
        }];
        sekmeler.extend(self.sekmeler().into_iter().map(|(k, n)| SekmeG {
            secili: k == kat,
            varsayilan: varsayilan.as_deref() == Some(k.as_str()),
            simge: self.defter.as_ref().map_or("", |d| d.simge(&k)).into(),
            ad: k,
            sayi: Some(n).filter(|n| *n > 0),
        }));
        let bant = match (&aranan, cop) {
            (Some(_), _) if akilli.is_some() => Some(Bant::Arama {
                ad: "Akıllı liste: ".into(),
                sorgu: akilli.map_or("", Akilli::ad).into(),
                sag: format!("{toplam} not içinde {}", liste.len()),
            }),
            (Some(_), _) => {
                let (ad, ne) = if self.anlam().is_some() {
                    ("Anlamsal arama", "ilgili")
                } else if etiket.is_some() {
                    ("Etiket", "etiketli")
                } else {
                    ("Arama sonuçları", "eşleşme")
                };
                Some(Bant::Arama {
                    ad: format!("{ad}: "),
                    sorgu: g[1..].trim().to_owned(),
                    sag: format!("{toplam} not içinde {} {ne}", liste.len()),
                })
            }
            (_, true) => Some(Bant::Cop {
                baslik: "🗑 Çöp".into(),
                ipucu: ":getir geri getirir · :bosalt kalıcı siler · Esc çık".into(),
            }),
            _ => None,
        };
        let sabitler = (bant.is_none())
            .then(|| {
                let s: Vec<(&i64, &Not)> = d.notlar.iter().filter(|(_, n)| n.sabit && !n.silindi).collect();
                (!s.is_empty()).then(|| {
                    (
                        format!("📌  SABİTLENENLER ({})", s.len()),
                        s.into_iter()
                            .take(5)
                            .map(|(id, n)| SabitG { id: *id, metin: self.onizleme(*id, n, 90), kat: n.kat.clone() })
                            .collect(),
                    )
                })
            })
            .flatten();
        let vurgu = self.vurgu();
        // Sayfaya sığmayanlar: notlarda en eskiler üstte, `?hatirlatma`da (en yakın başta) en uzaklar sonda kalır.
        let gizli = liste.len().saturating_sub(self.sinir);
        let sonraki = akilli == Some(Akilli::Hatirlatma);
        let gorunen = if sonraki { &liste[..liste.len() - gizli] } else { &liste[gizli..] };
        let mut ogeler = Vec::new();
        if gizli > 0 && !sonraki {
            ogeler.push(Oge::DahaEski(format!("Daha eski {gizli} not")));
        }
        let bugun = parca::simdi().date();
        let mut son_gun = String::new();
        for &(id, n) in gorunen {
            let gun = parca::gun(id, bugun);
            if akilli.is_none() && gun != son_gun {
                ogeler.push(Oge::Gun(gun.clone()));
                son_gun = gun;
            }
            let ip = (self.secili == Some(id)).then(|| {
                (if cop { ":getir" } else { ":duzenle  :sabitle  :hatirlat  :listele  :duzelt  :sil" }).to_owned()
            });
            let mut balon = self.balon(id, n, &vurgu, aranan.is_some() || cop);
            if akilli == Some(Akilli::Acik) {
                acik_maddeler(&mut balon);
            }
            self.katla(&mut balon, &vurgu);
            ogeler.push(Oge::Not { balon, ip });
        }
        if gizli > 0 && sonraki {
            ogeler.push(Oge::DahaEski(format!("Daha sonraki {gizli} hatırlatma")));
        }
        let ai = self.ai_karti();
        let bos = (liste.is_empty() && self.is_.is_none())
            .then(|| (if aranan.is_some() { "Eşleşen not yok" } else { "Not yok" }).to_owned());
        Ekran::Ana(Box::new(Ana {
            sekmeler,
            rozet: self.rozet(),
            sayi: format!("{} not", liste.len()),
            gizlilik: self.gizlilik(),
            bant,
            sabitler,
            ogeler,
            oneri_seridi: self.oneri_seridi(),
            ai,
            bos,
            oneri_kutusu: kip.map(|k| self.oneri_kutusu(k)),
            kacan: self.kacan.clone(),
            alt,
        }))
    }

    fn ayar_gorunumu(&self) -> Ekran {
        use gorunum::{AyarG, ModelG, YerelDurum, YerelG};
        let Some(e) = &self.ayar else { return Ekran::Hata(String::new()) };
        let secim = self.zeka.secim.as_ref();
        let model_g = |s: Saglayici, m: &Model| ModelG {
            saglayici: s,
            ad: m.ad.clone(),
            not: m.not.clone(),
            secili: secim.is_some_and(|x| x.0 == s && x.1 == m.ad),
        };
        let yerel = e
            .yerel
            .iter()
            .map(|(s, d)| YerelG {
                saglayici: *s,
                ad: s.ad().into(),
                adres: s.adres().into(),
                durum: match d {
                    Durum::Bakiliyor => YerelDurum::Bakiliyor,
                    Durum::Hazir(_) if *s == Saglayici::Apple => YerelDurum::Hazir,
                    Durum::Hazir(_) => YerelDurum::Calisiyor,
                    Durum::Hata(h) => {
                        YerelDurum::Hata(if h == "Bağlanılamadı" { "Algılanmadı".into() } else { h.clone() })
                    }
                },
                modeller: match d {
                    Durum::Hazir(m) => Some(m.iter().map(|x| model_g(*s, x)).collect()),
                    _ => None,
                },
            })
            .collect();
        let b = self.zeka.bulut;
        let bulut_durum = match &e.bulut {
            Durum::Hazir(m) if !m.is_empty() => format!("{} model önbellekte", m.len()),
            Durum::Bakiliyor => "Getiriliyor…".into(),
            Durum::Hata(h) => h.clone(),
            Durum::Hazir(_) => String::new(),
        };
        let (arama_kutusu, bulut_modeller) = match &e.bulut {
            Durum::Hazir(m) if !m.is_empty() => {
                let s = sade(&e.suzgec);
                (m.len() > 8, m.iter().filter(|x| sade(&x.ad).contains(&s)).take(150).map(|x| model_g(b, x)).collect())
            }
            _ => (false, Vec::new()),
        };
        let etkin = match self.zeka.etkin() {
            Some((s, m)) => format!(
                "● Etkin: {} · {}",
                if s.yerel() { "Yerel" } else { "Bulut" },
                if s == Saglayici::Apple { "Apple" } else { m }
            ),
            None => "Yapay zekâ kapalı".into(),
        };
        Ekran::Ayar(Box::new(AyarG {
            etkin,
            acik: self.zeka.acik,
            oneri: self.zeka.oneri,
            hata: e.hata.clone(),
            yerel,
            bulut: b,
            anahtar_var: e.anahtar_var,
            getir_aktif: e.getir(b),
            bulut_durum,
            bulut_hata: matches!(e.bulut, Durum::Hata(_)),
            arama_kutusu,
            bulut_modeller,
        }))
    }

    /// Defteri `adim` kayda kadar baştan oynatır; o günden bu yana silinen ya da değişen notlar soluk görünür,
    /// tıklanınca o hâliyle geri gelir. Bugün gizli olan notun eski sürümü de kilitlidir. En son 200 not görünür.
    fn zaman_gorunumu(&self, g: &[(i64, Not)], adim: usize, alt: gorunum::Alt) -> gorunum::ZamanG {
        let mut o: BTreeMap<i64, &Not> = BTreeMap::new();
        for (id, n) in &g[..adim.min(g.len())] {
            o.insert(*id, n);
        }
        let hepsi = self.kat == COP || self.kat == TUMU;
        let o: Vec<_> = o.into_iter().filter(|(_, n)| !n.silindi && (hepsi || n.kat == self.kat)).collect();
        let notlar = o[o.len().saturating_sub(SAYFA)..]
            .iter()
            .map(|&(id, n)| {
                let simdi = self.not_ref(id);
                let fark = match simdi {
                    Some(s) if s == n => None,
                    Some(s) if s.silindi => Some("şimdi çöpte · tıkla, geri gelsin"),
                    Some(_) => Some("sonra değişti · tıkla, bu hâli dönsün"),
                    None => Some("kalıcı silindi · tıkla, geri gelsin"),
                };
                // Tek satırlık önizleme: ekran yalnız görünen satırları çizer.
                let kilitli = simdi.is_some_and(Not::gizli_mi);
                gorunum::ZamanNot {
                    id,
                    metin: if kilitli { "🔒 Gizli not".into() } else { self.onizleme(id, n, 120) },
                    alt: fark.map_or_else(|| an(id), |f| format!("{} · {f}", an(id))),
                    soluk: fark.is_some(),
                }
            })
            .collect();
        gorunum::ZamanG {
            baslik: format!("⏪ Zaman makinesi · #{} · {adim}/{} kayıt · Esc çıkar", self.kat, g.len()),
            notlar,
            adim,
            toplam: g.len(),
            alt,
        }
    }

    /// Ekranda görünen bütün metinler (testler için kısayol).
    pub fn metinler(&self) -> Vec<String> {
        self.gorunum().metinler()
    }

    pub fn var(&self, s: &str) -> bool {
        self.gorunum().var(s)
    }
}
