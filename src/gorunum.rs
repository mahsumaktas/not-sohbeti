//! Ekranın çerçevesiz anlatımı: çekirdek her seferinde ne gösterileceğini bu yapılarla verir, GPUI katmanı yalnız çizer.
//! Testler aynı yapıdan görünür metinleri okur; böylece ekranda ne yazıyorsa testte de o görünür.

use crate::M;
use crate::zeka::Saglayici;
use std::ops::Range;

/// Aranan sözcüklerin vurgulandığı düz metin: `vurgu` ve `kalin` bayt aralıklarıdır (`metin` içinde; `**` işaretleri
/// çıkarılmıştır).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Vurgulu {
    pub metin: String,
    pub vurgu: Vec<Range<usize>>,
    pub kalin: Vec<Range<usize>>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Satir {
    /// Listeli notun ilk satırı kalın başlık olur.
    Baslik(Vurgulu),
    Duz(Vurgulu),
    Madde {
        yapildi: bool,
        metin: Vurgulu,
        no: usize,
    },
    Kod(String),
    Baglanti(String),
    /// `# Başlık`: `seviye` 1-6. Listeli notun ilk satırı olan `Baslik`ten ayrıdır.
    Bolum {
        seviye: u8,
        metin: Vurgulu,
    },
    /// Kutusuz `- madde`; `girinti` iç içe düzey.
    Imli {
        girinti: usize,
        metin: Vurgulu,
    },
    Numarali {
        girinti: usize,
        no: usize,
        metin: Vurgulu,
    },
    Alinti(Vurgulu),
    /// Satır satır hücreler; ilk satır başlıktır.
    Tablo(Vec<Vec<Vurgulu>>),
    /// `gosterilen` maskeli ya da açık değerdir; `ham` kopyalanır.
    Gizli {
        etiket: String,
        gosterilen: String,
        ham: String,
        acik: bool,
        no: usize,
    },
}

/// Uzun notun katlanma durumu; yalnız çizimi keser (kopyalama, düzenleme, gizli değerler değişmez).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Katlama {
    /// Kısa not, seçili/düzenlenen not ya da eşleşmesi katlı kısımda kalacak not: tam görünür, bağlantı yok.
    #[default]
    Yok,
    /// İlk satırlar çizilir, `govde` zaten kesilmiştir; alan gizli kalan görünen satır sayısıdır ("devamı" açar).
    Katli(usize),
    /// Kullanıcı açtı ("daralt" kapatır).
    Acik,
}

/// Balonun görünen satır sayısı: tablo her satırıyla, kod bloğu her satırıyla sayılır; sarılan uzun satır tek satırdır.
pub fn satir_olcusu(s: &Satir) -> usize {
    match s {
        Satir::Tablo(t) => t.len().max(1),
        Satir::Kod(k) => k.lines().count().max(1),
        _ => 1,
    }
}

/// Biçimli ya da uzun not pencereye yayılır; kısa liste ve kod sabit genişlikte kalır.
pub fn yayilir(govde: &[Satir]) -> bool {
    govde.len() > 8
        || govde.iter().any(|s| {
            matches!(
                s,
                Satir::Tablo(_) | Satir::Bolum { .. } | Satir::Alinti(_) | Satir::Imli { .. } | Satir::Numarali { .. }
            )
        })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Balon {
    pub id: i64,
    pub secili: bool,
    /// Liste, kod, tablo ya da uzun not: beyaz kart; kullanılabilir genişliğe yayılır (kısa düz not içerik kadar kalır).
    pub genis: bool,
    /// Kart pencerenin geniş kısmına yayılır (katlanmadan önceki gövdeye göre; katlama genişliği oynatmaz).
    pub yayil: bool,
    pub katla: Katlama,
    pub govde: Vec<Satir>,
    pub sayac: Option<String>,
    pub kat: Option<String>,
    pub zil: Option<String>,
    pub sabit: bool,
    pub saat: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Oge {
    DahaEski(String),
    Gun(String),
    /// `ip`: seçili notun altında beliren komut ipucu.
    Not {
        balon: Balon,
        ip: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct SekmeG {
    pub ad: String,
    /// Kategorinin simgesi (yoksa boş); sekmede adın önünde görünür.
    pub simge: String,
    pub sayi: Option<usize>,
    pub secili: bool,
    /// Varsayılan kategori: ilk sekmede durur, açılışta seçilir.
    pub varsayilan: bool,
}

impl SekmeG {
    /// Sekmede görünen yazı: simge varsa adın önünde.
    pub fn etiket(&self) -> String {
        if self.simge.is_empty() { self.ad.clone() } else { format!("{} {}", self.simge, self.ad) }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct RozetG {
    pub yerel: bool,
    pub metin: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SabitG {
    pub id: i64,
    pub metin: String,
    pub kat: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Bant {
    Arama { ad: String, sorgu: String, sag: String },
    Cop { baslik: String, ipucu: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct OneriSeridi {
    pub baslik: String,
    pub kat: Option<String>,
    pub zil: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OneriOgesi {
    pub ad: String,
    pub aciklama: String,
    pub on: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OneriKutusu {
    /// `#` ya da `:`.
    pub kip: char,
    pub baslik: String,
    /// İlk görünen önerinin sırası (tıklama `bas + i` seçer).
    pub bas: usize,
    pub ogeler: Vec<OneriOgesi>,
    pub ipucu: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ListeOgesi {
    Baslik(String),
    Madde(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum AiGovde {
    Hata(String),
    Dusunuyor(String),
    Liste(Vec<ListeOgesi>),
    Metin(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct AiDugme {
    pub etiket: String,
    pub m: M,
    pub birincil: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AiKarti {
    pub baslik: String,
    pub sag: Option<String>,
    /// Düzeltme kartında "Düzeltilmiş / Kısa özet" ayrımı: (özet mi).
    pub sekme: Option<bool>,
    pub govde: AiGovde,
    pub kaynaklar: Vec<(i64, String)>,
    pub dugmeler: Vec<AiDugme>,
    pub ipucu: String,
    /// Soru cevabı sola yaslı ve geniştir.
    pub sola: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SagIpucu {
    Kilavuz(String),
    Sayi { sayi: String, ek: Option<String> },
}

/// Ekranın altındaki yazma satırı ve üstündeki ileti.
#[derive(Clone, Debug, PartialEq)]
pub struct Alt {
    /// `(hata mı, metin)`; not düzenlenirken bu kip de burada söylenir.
    pub mesaj: Option<(bool, String)>,
    pub sag: SagIpucu,
    pub arama: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ana {
    pub sekmeler: Vec<SekmeG>,
    pub rozet: Option<RozetG>,
    pub sayi: String,
    pub gizlilik: Option<String>,
    pub bant: Option<Bant>,
    pub sabitler: Option<(String, Vec<SabitG>)>,
    pub ogeler: Vec<Oge>,
    pub oneri_seridi: Option<OneriSeridi>,
    pub ai: Option<AiKarti>,
    pub bos: Option<String>,
    pub oneri_kutusu: Option<OneriKutusu>,
    /// Gösterilemeyen ya da kaçırılan hatırlatmalar: "Tamam"a basılana kadar durur.
    pub kacan: Vec<String>,
    pub alt: Alt,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ZamanNot {
    pub id: i64,
    pub metin: String,
    pub alt: String,
    pub soluk: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ZamanG {
    pub baslik: String,
    pub notlar: Vec<ZamanNot>,
    pub adim: usize,
    pub toplam: usize,
    pub alt: Alt,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModelG {
    pub saglayici: Saglayici,
    pub ad: String,
    pub not: String,
    pub secili: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum YerelDurum {
    Bakiliyor,
    Hazir,
    Calisiyor,
    /// Algılanmadı ya da hata metni.
    Hata(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct YerelG {
    pub saglayici: Saglayici,
    pub ad: String,
    pub adres: String,
    pub durum: YerelDurum,
    /// `None`: liste henüz gelmedi; boşsa "Yüklü model yok".
    pub modeller: Option<Vec<ModelG>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AyarG {
    pub etkin: String,
    pub acik: bool,
    pub oneri: bool,
    pub hata: Option<String>,
    pub yerel: Vec<YerelG>,
    pub bulut: Saglayici,
    pub anahtar_var: bool,
    pub getir_aktif: bool,
    pub bulut_durum: String,
    pub bulut_hata: bool,
    /// Yeterince model varsa arama kutusu gösterilir.
    pub arama_kutusu: bool,
    pub bulut_modeller: Vec<ModelG>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ekran {
    Hata(String),
    Ayar(Box<AyarG>),
    Serit { son: String, alt: Alt },
    Zaman(Box<ZamanG>),
    Ana(Box<Ana>),
}

impl Vurgulu {
    fn ekle(o: &mut Vec<String>, v: &Self) {
        o.push(v.metin.clone());
    }
}

impl Alt {
    fn metinler(&self, o: &mut Vec<String>) {
        if let Some((_, m)) = &self.mesaj {
            o.push(m.clone());
        }
        match &self.sag {
            SagIpucu::Kilavuz(k) => o.push(k.clone()),
            SagIpucu::Sayi { sayi, ek } => {
                o.push(sayi.clone());
                o.extend(ek.clone());
            }
        }
    }
}

impl Ekran {
    /// Ekranda görünen bütün metinler; testler "şu yazı görünüyor mu" diye bunlara bakar.
    pub fn metinler(&self) -> Vec<String> {
        let mut o = Vec::new();
        match self {
            Self::Hata(e) => o.push(e.clone()),
            Self::Serit { son, alt } => {
                o.push(son.clone());
                alt.metinler(&mut o);
            }
            Self::Zaman(z) => {
                o.push(z.baslik.clone());
                for n in &z.notlar {
                    o.push(n.metin.clone());
                    o.push(n.alt.clone());
                }
                z.alt.metinler(&mut o);
            }
            Self::Ayar(a) => a.metinler(&mut o),
            Self::Ana(a) => a.metinler(&mut o),
        }
        o
    }

    pub fn var(&self, s: &str) -> bool {
        self.metinler().iter().any(|m| m.contains(s))
    }
}

impl Ana {
    fn metinler(&self, o: &mut Vec<String>) {
        for s in &self.sekmeler {
            o.push(s.etiket());
            o.extend(s.sayi.map(|n| n.to_string()));
        }
        o.extend(self.rozet.iter().map(|r| r.metin.clone()));
        o.extend(self.kacan.iter().cloned());
        o.push(self.sayi.clone());
        o.extend(self.gizlilik.clone());
        match &self.bant {
            Some(Bant::Arama { ad, sorgu, sag }) => o.extend([ad.clone(), sorgu.clone(), sag.clone()]),
            Some(Bant::Cop { baslik, ipucu }) => o.extend([baslik.clone(), ipucu.clone()]),
            None => {}
        }
        if let Some((b, s)) = &self.sabitler {
            o.push(b.clone());
            for x in s {
                o.extend([x.metin.clone(), format!("#{}", x.kat)]);
            }
        }
        for g in &self.ogeler {
            match g {
                Oge::DahaEski(m) | Oge::Gun(m) => o.push(m.clone()),
                Oge::Not { balon, ip } => {
                    balon.metinler(o);
                    o.extend(ip.clone());
                }
            }
        }
        if let Some(s) = &self.oneri_seridi {
            o.push(s.baslik.clone());
            o.extend(s.kat.iter().map(|k| format!("#{k} ✓")));
            o.extend(s.zil.iter().map(|z| format!("🔔 {z} hatırlat")));
        }
        if let Some(k) = &self.ai {
            k.metinler(o);
        }
        o.extend(self.bos.clone());
        if let Some(k) = &self.oneri_kutusu {
            o.push(k.baslik.clone());
            for x in &k.ogeler {
                o.extend([x.ad.clone(), x.aciklama.clone()]);
            }
            o.push(k.ipucu.clone());
        }
        self.alt.metinler(o);
    }
}

impl Balon {
    fn metinler(&self, o: &mut Vec<String>) {
        for s in &self.govde {
            match s {
                Satir::Baslik(v)
                | Satir::Duz(v)
                | Satir::Madde { metin: v, .. }
                | Satir::Bolum { metin: v, .. }
                | Satir::Imli { metin: v, .. }
                | Satir::Numarali { metin: v, .. }
                | Satir::Alinti(v) => Vurgulu::ekle(o, v),
                Satir::Tablo(satirlar) => satirlar.iter().flatten().for_each(|v| Vurgulu::ekle(o, v)),
                Satir::Kod(k) | Satir::Baglanti(k) => o.push(k.clone()),
                Satir::Gizli { etiket, gosterilen, acik, .. } => {
                    o.extend((!etiket.is_empty()).then(|| format!("{etiket}:")));
                    o.push(gosterilen.clone());
                    o.push((if *acik { "Gizle" } else { "Göster" }).into());
                }
            }
        }
        match self.katla {
            Katlama::Yok => {}
            Katlama::Katli(_) => o.push("devamı".into()),
            Katlama::Acik => o.push("daralt".into()),
        }
        o.extend(self.sayac.clone());
        o.extend(self.kat.clone());
        o.extend(self.zil.iter().map(|z| format!("🔔 {z} hatırlatma")));
        o.push(self.saat.clone());
    }
}

impl AiKarti {
    fn metinler(&self, o: &mut Vec<String>) {
        o.push(self.baslik.clone());
        o.extend(self.sag.clone());
        match &self.govde {
            AiGovde::Hata(h) => o.push(format!("Olmadı: {h}")),
            AiGovde::Dusunuyor(m) | AiGovde::Metin(m) => o.push(m.clone()),
            AiGovde::Liste(l) => {
                for x in l {
                    match x {
                        ListeOgesi::Baslik(m) | ListeOgesi::Madde(m) => o.push(m.clone()),
                    }
                }
            }
        }
        if !self.kaynaklar.is_empty() {
            o.push("Kaynaklar".into());
            o.extend(self.kaynaklar.iter().map(|k| k.1.clone()));
        }
        o.extend(self.dugmeler.iter().map(|d| d.etiket.clone()));
        o.push(self.ipucu.clone());
    }
}

impl AyarG {
    fn metinler(&self, o: &mut Vec<String>) {
        o.extend(["← Notlar".into(), "Yapay Zekâ Ayarları".into(), self.etkin.clone()]);
        o.push((if self.acik { "Açık" } else { "Kapalı" }).into());
        o.extend(self.hata.clone());
        o.extend(["Yerel Modeller".into(), "Çevrimdışı · Veriler Mac'te kalır".into()]);
        for y in &self.yerel {
            o.extend([y.ad.clone(), y.adres.clone()]);
            match &y.durum {
                YerelDurum::Bakiliyor => o.push("Bakılıyor…".into()),
                YerelDurum::Hazir => o.push("Hazır".into()),
                YerelDurum::Calisiyor => o.push("Çalışıyor".into()),
                YerelDurum::Hata(h) => o.extend([h.clone(), "Yenile".into()]),
            }
            if let Some(m) = &y.modeller {
                if m.is_empty() {
                    o.push("Yüklü model yok".into());
                }
                for x in m.iter().take(8) {
                    o.extend([x.ad.clone(), x.not.clone()]);
                }
            }
        }
        o.extend([
            "Bulut Sağlayıcılar".into(),
            "Kendi API anahtarın · Doğrudan bağlantı".into(),
            "Sağlayıcı".into(),
            self.bulut.ad().into(),
            "API Anahtarı".into(),
            "macOS Anahtar Zinciri'nde cihaza özel saklanır".into(),
            "Modelleri getir".into(),
            self.bulut_durum.clone(),
        ]);
        if self.anahtar_var {
            o.push("Sil".into());
        } else {
            o.push("Kaydet".into());
        }
        for x in &self.bulut_modeller {
            o.extend([x.ad.clone(), x.not.clone()]);
        }
        o.push("Yapay zekâ kapalıyken sıfır ağ çağrısı; uygulama bugünkü kadar hafif kalır.".into());
    }
}
