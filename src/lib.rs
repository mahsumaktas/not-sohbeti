//! Nano not defteri. Her değişiklik `notlar.txt`nin sonuna tek satır olarak eklenir, hiçbir şey ezilmez:
//! `kimlik ⇥ durum ⇥ kategori ⇥ metin ⇥`. Aynı kimliğin son satırı geçerlidir.
//! Durum: bit 0 çöpte, bit 1 sabit, bit 2 gizli; `;` ardından hatırlatma anı (epoch ms). Her yazma `#n` satırıyla başlar: ardından gelen n kayıt tek işlemdir,
//! biri eksik ya da bozuksa hiçbiri uygulanmaz. Eski günlüklerde `#n` ve gizli biti yoktur; hepsi okunur,
//! eski sürüm de yeni günlüğü okur (`#n` satırını atlar). Eski sürümün yazdığı tekrar alanı (`;gun:9:0`) yok sayılır:
//! hatırlatma bir kez çalar.

mod ag;
mod bildirim;
mod cekirdek;
pub mod ekran;
pub mod gorunum;
pub mod html;
pub mod parca;
pub mod sistem;
pub mod zeka;

use jiff::{Timestamp, tz::TimeZone};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File, Permissions},
    io::{self, Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

pub const COP: &str = "🗑 Çöp";
pub const TUMU: &str = "Tümü";
const SAYFA: usize = 200;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Not {
    pub silindi: bool,
    pub sabit: bool,
    /// Bir kez gizli olan not gizli kalır: kategorisinin adı değişse, geri alınsa ya da taşınsa da.
    pub gizli: bool,
    pub hatirlat: Option<i64>,
    pub kat: String,
    pub metin: String,
}

impl Not {
    /// Tek gizlilik kuralı: `#gizli` adlı kategoride yazılmış ya da bir kez gizli olmuş not.
    pub fn gizli_mi(&self) -> bool {
        self.gizli || sade(&self.kat).contains("gizli")
    }
}

/// Anahtar: oluşturulma anı (epoch milisaniyesi).
type Notlar = BTreeMap<i64, Not>;

pub struct Defter {
    yol: PathBuf,
    dosya: File,
    pub notlar: Notlar,
    /// Açılışta okunamayan kayıt.
    pub uyari: Option<String>,
    /// Çöp arkada boşaltılırken yazılan kayıtlar: sıkıştırılmış günlüğün sonuna eklenir.
    sikistir: Option<String>,
    /// Kategori sırası ve simgeleri (`kategoriler.txt`: satır başına `ad ⇥ simge`); listede olmayan kategori sona gelir.
    /// Varsayılan kategorinin satırında üçüncü sütun `1` durur (eski iki sütunlu dosya aynen okunur).
    duzen: Vec<(String, String)>,
    /// Varsayılan kategori: Tümü'nden sonra ilk sekmedir, uygulama onda açılır.
    varsayilan: Option<String>,
}

/// Kategori sırası ve simgeleri bu dosyada durur (notlar.txt'ye dokunulmaz).
pub const KAT_DOSYASI: &str = "kategoriler.txt";
const KAT_DOSYA_SINIRI: u64 = 1 << 20;
const KAT_SAYISI_SINIRI: usize = 1000;

/// Simge: boşluksuz, denetim karakteri taşımayan, en çok 12 karakterlik (bileşik emoji dizisi) tek parça.
pub fn simge_gecerli(s: &str) -> bool {
    !s.is_empty() && s.chars().count() <= 12 && s.chars().all(|c| !c.is_whitespace() && !c.is_control())
}

/// `kategoriler.txt`yi okur. Yok, okunamaz ya da bozuksa boş döner (uygulama eskisi gibi çalışır); bozuk satır atlanır,
/// tekrar eden ad ilk satırıyla kalır, geçersiz simge boş sayılır. Üçüncü sütun yalnız `1` olabilir (varsayılan);
/// ilk işaretli satır kazanır.
fn kat_duzeni_oku(yol: &Path) -> (Vec<(String, String)>, Option<String>) {
    let Ok(b) = dosya_oku(yol, KAT_DOSYA_SINIRI) else { return Default::default() };
    let Ok(s) = String::from_utf8(b) else { return Default::default() };
    let (mut d, mut gorulen, mut varsayilan) = (Vec::new(), HashSet::new(), None);
    for l in s.lines() {
        let mut p = l.split('\t');
        let (Some(ad), simge, isaret, None) = (p.next(), p.next(), p.next(), p.next()) else { continue };
        if isaret.is_some_and(|i| i != "1") {
            continue;
        }
        let (ad, simge) = (coz(ad), simge.map(coz).unwrap_or_default());
        if ad.is_empty() || ad == COP || ad == TUMU || !gorulen.insert(ad.clone()) {
            continue;
        }
        if isaret.is_some() && varsayilan.is_none() {
            varsayilan = Some(ad.clone());
        }
        d.push((ad, if simge_gecerli(&simge) { simge } else { String::new() }));
        if d.len() >= KAT_SAYISI_SINIRI {
            break;
        }
    }
    (d, varsayilan)
}

fn kacir(s: &str) -> String {
    s.replace('\\', r"\\").replace('\t', r"\t").replace('\n', r"\n").replace('\r', r"\r")
}

fn coz(s: &str) -> String {
    let mut c = s.chars();
    std::iter::from_fn(|| match c.next()? {
        '\\' => c.next().map(|k| match k {
            't' => '\t',
            'n' => '\n',
            'r' => '\r',
            k => k,
        }),
        k => Some(k),
    })
    .collect()
}

// Satır başındaki `\n`, yarım kalmış bir önceki yazmayı yeni kayıttan ayırır.
fn satir(id: i64, n: &Not) -> String {
    let durum = u8::from(n.silindi) | u8::from(n.sabit) << 1 | u8::from(n.gizli) << 2;
    let h = n.hatirlat.map(|h| format!(";{h}")).unwrap_or_default();
    format!("\n{id}\t{durum}{h}\t{}\t{}\t", kacir(&n.kat), kacir(&n.metin))
}

/// Geçersiz UTF-8 ya da bozuk durum alanı taşıyan satır okunmaz: aynı notun önceki sağlam sürümü geçerli kalır.
fn ayristir(b: &[u8]) -> Option<(i64, Not)> {
    let s = std::str::from_utf8(b.strip_suffix(b"\r").unwrap_or(b)).ok()?;
    let [id, durum, kat, metin, ""] = s.split('\t').collect::<Vec<_>>()[..] else { return None };
    let mut p = durum.split(';');
    let d: u8 = p.next()?.parse().ok()?;
    let h = p.next().map(str::parse).transpose().ok()?;
    let (silindi, sabit, gizli) = (d & 1 != 0, d & 2 != 0, d & 4 != 0);
    Some((id.parse().ok()?, Not { silindi, sabit, gizli, hatirlat: h, kat: coz(kat), metin: coz(metin) }))
}

/// Günlüğü satır satır oynatır: kayıtlar yazıldıkları sırayla `f`'e gider; okunamayan kayıt sayısını döndürür. Dosyanın
/// tamamı belleğe alınmaz. `#n` işlemi bir sonraki `#` satırında biter: n kayıt tam ve sağlam değilse (başlık bozuk ya da
/// 0 ise de) hiçbiri uygulanmaz, ardından gelen işlem etkilenmez. Bir kez gizli olan not sonraki sürümlerinde de gizlidir.
fn oku(r: impl io::BufRead, mut f: impl FnMut(i64, Not)) -> io::Result<usize> {
    let (mut bozuk, mut gizli, mut hata) = (0, HashSet::new(), None);
    {
        let satirlar = r.split(b'\n').map_while(|l| l.map_err(|e| hata = Some(e)).ok()).filter(|l| !l.is_empty());
        let mut satirlar = satirlar.peekable();
        while let Some(l) = satirlar.next() {
            let baslik = l.strip_prefix(b"#");
            let n = match baslik {
                Some(b) => std::str::from_utf8(b.trim_ascii_end()).ok().and_then(|s| s.parse().ok()).filter(|&n| n > 0),
                None => Some(1),
            };
            let mut parca = if baslik.is_some() { Vec::new() } else { vec![ayristir(&l)] };
            while baslik.is_some()
                && let Some(s) = satirlar.next_if(|s| !s.starts_with(b"#") && n.is_none_or(|n| parca.len() < n))
            {
                parca.push(ayristir(&s));
            }
            if n != Some(parca.len()) || parca.iter().any(Option::is_none) {
                bozuk += parca.len().max(1);
                continue;
            }
            for (id, mut n) in parca.into_iter().flatten() {
                n.gizli = n.gizli_mi() || gizli.contains(&id);
                if n.gizli {
                    gizli.insert(id);
                }
                f(id, n);
            }
        }
    }
    hata.map_or(Ok(bozuk), Err)
}

/// Günlük dosyasının en son hâli: her notun son sürümü ve okunamayan kayıt sayısı.
fn son_hal(yol: &Path) -> io::Result<(Notlar, usize)> {
    let mut notlar = Notlar::new();
    let bozuk = oku(io::BufReader::with_capacity(1 << 16, File::open(yol)?), |id, n| {
        notlar.insert(id, n);
    })?;
    Ok((notlar, bozuk))
}

fn dosya_ac(yol: &Path) -> io::Result<File> {
    let d = File::options().create(true).append(true).mode(0o600).open(yol)?;
    d.try_lock().map_err(|_| io::Error::other("Not Sohbeti zaten açık."))?;
    let _ = d.set_permissions(Permissions::from_mode(0o600));
    Ok(d)
}

/// Darwin `O_NONBLOCK`: FIFO ya da aygıt açılırken beklenmez.
const BEKLEMESIZ: i32 = 0x4;

/// Yalnız normal dosyayı, en çok `sinir` bayt okur. Denetim açılan tutamakta yapılır: açarken beklenmez (FIFO), yol
/// arada değişse de denetim kaçmaz. Sınırı aşan dosya `FileTooLarge`.
pub(crate) fn dosya_oku(y: &Path, sinir: u64) -> io::Result<Vec<u8>> {
    let f = File::options().read(true).custom_flags(BEKLEMESIZ).open(y)?;
    let m = f.metadata()?;
    if !m.is_file() {
        return Err(io::Error::other("normal dosya değil"));
    }
    if m.len() > sinir {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let mut b = Vec::new();
    f.take(sinir).read_to_end(&mut b)?;
    Ok(b)
}

/// `yol`u atomik yazar (0600): önce geçici dosya, sonra yeniden adlandırma; yarım dosya kalmaz. Geçici dosya bu işe
/// ayrılır (`.ad.n.yeni`, `create_new`): yanındaki var olan dosyaya ya da bağa dokunulmaz.
pub(crate) fn ozel_yaz(yol: &Path, icerik: &[u8]) -> io::Result<()> {
    ozel_doldur(yol, |f| f.write_all(icerik))
}

/// `ozel_yaz`, içeriği `yaz` üretir (ör. dosya kopyası).
pub(crate) fn ozel_doldur(yol: &Path, yaz: impl FnOnce(&mut File) -> io::Result<()>) -> io::Result<()> {
    let ad = yol.file_name().unwrap_or_default().to_string_lossy();
    let mut i = 0;
    let (gecici, mut f) = loop {
        let g = yol.with_file_name(format!(".{ad}.{i}.yeni"));
        match File::options().write(true).create_new(true).mode(0o600).open(&g) {
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && i < 100 => i += 1,
            r => break (g, r?),
        }
    };
    let sonuc = yaz(&mut f).and_then(|()| f.sync_all()).and_then(|()| fs::rename(&gecici, yol));
    if sonuc.is_err() {
        let _ = fs::remove_file(&gecici);
    }
    sonuc
}

/// `klasor/ad.uzanti`, o ad tutulmuşsa `ad (2).uzanti`, …: var olan dosya ezilmez; yazım atomik ve 0600.
pub fn yeni_dosya(klasor: &Path, ad: &str, uzanti: &str, icerik: &[u8]) -> io::Result<PathBuf> {
    fs::create_dir_all(klasor)?;
    let adi = |i: usize| klasor.join(if i < 2 { format!("{ad}.{uzanti}") } else { format!("{ad} ({i}).{uzanti}") });
    let bos = (1..1000).map(adi).find(|y| fs::symlink_metadata(y).is_err());
    let bos = bos.ok_or_else(|| io::Error::other("Boş dosya adı bulunamadı"))?;
    ozel_yaz(&bos, icerik).map(|()| bos)
}

/// Metnin not günlüğü (ya da yedeği) olup olmadığı: içe almada ve bırakmada açılmaz, yoksa gizli notlar açığa düşer.
pub fn gunluk_mu(b: &[u8]) -> bool {
    let mut var = false;
    let _ = oku(b, |_, _| var = true);
    var
}

impl Defter {
    pub fn ac(dizin: &Path) -> io::Result<Self> {
        fs::create_dir_all(dizin.join("yedekler"))?;
        for d in [dizin.to_owned(), dizin.join("yedekler")] {
            let _ = fs::set_permissions(d, Permissions::from_mode(0o700));
        }
        let yol = dizin.join("notlar.txt");
        let dosya = dosya_ac(&yol)?;
        let (notlar, bozuk) = son_hal(&yol)?;
        let uyari = (bozuk > 0).then(|| format!("Günlükte okunamayan {bozuk} kayıt atlandı (yedekler/ klasörüne bak)"));
        let (duzen, varsayilan) = kat_duzeni_oku(&dizin.join(KAT_DOSYASI));
        Ok(Self { yol, dosya, notlar, uyari, sikistir: None, duzen, varsayilan })
    }

    /// Haftanın her günü için bir otomatik yedek (`yedekler/<gün>.txt`); kopya arkada alınır, alınamasa da defter açık.
    /// Okunamayan kayıt taşıyan günlük sağlam yedeğin üstüne yazılmaz, `<gün>-bozuk.txt` olur.
    pub fn otomatik_yedek(&self) -> Option<Arka> {
        let gun = Timestamp::now().as_second() / 86_400 % 7;
        let ek = if self.uyari.is_some() { "-bozuk" } else { "" };
        let hedef = self.yol.with_file_name("yedekler").join(format!("{gun}{ek}.txt"));
        fs::metadata(&self.yol).is_ok_and(|m| m.len() > 0).then(|| Arka::Kopya(self.yol.clone(), hedef))
    }

    /// Son yazımları diske indiren arka iş (kayıt arayüzü bekletmez).
    pub fn esitle_isi(&self) -> Option<Arka> {
        self.dosya.try_clone().ok().map(Arka::Esitle)
    }

    /// Çıkarken son yazımları bekleyerek diske indirir.
    pub fn esitle(&self) -> io::Result<()> {
        self.dosya.sync_all()
    }

    pub fn yeni_kimlik(&self) -> i64 {
        let simdi = Timestamp::now().as_millisecond();
        self.notlar.last_key_value().map_or(simdi, |(son, _)| simdi.max(son + 1))
    }

    /// Kayıtları tek işlem olarak diske indirir; değişen notların önceki hâlini döndürür. Gizli not gizli kalır.
    /// Yazma yarıda kalırsa bellek diskteki geçerli duruma döner (yarım işlem okunurken atlanır).
    pub fn yaz(&mut self, mut kayitlar: Vec<(i64, Not)>) -> io::Result<Vec<(i64, Not)>> {
        if kayitlar.is_empty() {
            return Ok(Vec::new());
        }
        for (id, n) in &mut kayitlar {
            n.gizli = n.gizli_mi() || self.notlar.get(id).is_some_and(Not::gizli_mi);
        }
        let s: String =
            format!("\n#{}", kayitlar.len()) + &kayitlar.iter().map(|(id, n)| satir(*id, n)).collect::<String>();
        if let Err(e) = self.dosya.write_all(s.as_bytes()) {
            if let Ok((n, _)) = son_hal(&self.yol) {
                self.notlar = n;
            }
            return Err(e);
        }
        if let Some(b) = &mut self.sikistir {
            b.push_str(&s);
        }
        Ok(kayitlar.into_iter().filter_map(|(id, n)| Some((id, self.notlar.insert(id, n)?))).collect())
    }

    /// Günlüğün bütün kayıtları, yazıldıkları sırayla: zaman makinesi bunları baştan oynatır.
    pub fn gecmis(&self) -> io::Result<Vec<(i64, Not)>> {
        let mut g = Vec::new();
        oku(io::BufReader::with_capacity(1 << 16, File::open(&self.yol)?), |id, n| g.push((id, n)))?;
        Ok(g)
    }

    /// Günlüğün anlık kopyası `hedef` klasörüne `not-sohbeti-<tarih>.txt` olarak yazılır (0600, var olan dosya
    /// ezilmez); yazım arkada.
    pub fn yedekle(&self, hedef: &Path) -> io::Result<Arka> {
        let ad = Timestamp::now().to_zoned_datetime(TimeZone::system()).strftime("not-sohbeti-%Y%m%d-%H%M%S");
        let icerik = fs::read(&self.yol)?;
        let ileti = ("Yedeklendi", "Yedeklenemedi");
        Ok(Arka::Yeni { klasor: hedef.into(), ad: ad.to_string(), uzanti: "txt", icerik, ileti })
    }

    /// Çöptekileri ve eski sürümleri kalıcı siler: bellekten hemen düşerler, sıkıştırılmış günlük arkada yazılır
    /// (`Arka::Sikistir`), `bosalt_bitir` yerine koyar. Boşaltma sürerken `None`.
    pub fn bosalt(&mut self) -> Option<Arka> {
        if self.sikistir.is_some() {
            return None;
        }
        self.notlar.retain(|_, n| !n.silindi);
        self.sikistir = Some(String::new());
        let icerik = self.notlar.iter().map(|(id, n)| satir(*id, n)).collect();
        Some(Arka::Sikistir(self.yol.with_extension("sikisik"), icerik))
    }

    /// Arkada yazılan sıkıştırılmış günlüğü yerine koyar; o arada yazılan kayıtlar sonuna eklenir. Olmazsa eski günlük
    /// yerinde kalır ve bellek ondan yeniden okunur: çöptekiler geri döner.
    pub fn bosalt_bitir(&mut self, sonuc: Result<(), String>) -> Result<(), String> {
        let (ek, gecici) = (self.sikistir.take().unwrap_or_default(), self.yol.with_extension("sikisik"));
        let r = sonuc.and_then(|()| {
            let mut yeni = dosya_ac(&gecici).map_err(|e| e.to_string())?;
            yeni.write_all(ek.as_bytes()).and_then(|()| fs::rename(&gecici, &self.yol)).map_err(|e| e.to_string())?;
            self.dosya = yeni;
            Ok(())
        });
        if r.is_err() {
            let _ = fs::remove_file(&gecici);
            if let Ok((n, _)) = son_hal(&self.yol) {
                self.notlar = n;
            }
        }
        r
    }

    /// Kategoriler `kategoriler.txt` sırasıyla, listede olmayanlar ilk notlarının sırasıyla sonda; `acik` henüz boş olsa
    /// da listededir. Çöp en sonda.
    pub fn kategoriler(&self, acik: &str) -> Vec<(String, usize)> {
        let (mut k, mut sira): (Vec<(String, usize)>, HashMap<&str, usize>) = (Vec::new(), HashMap::new());
        for n in self.notlar.values().filter(|n| !n.silindi) {
            let i = *sira.entry(&n.kat).or_insert_with(|| {
                k.push((n.kat.clone(), 0));
                k.len() - 1
            });
            k[i].1 += 1;
        }
        if acik != COP && acik != TUMU && !k.iter().any(|x| x.0 == acik) {
            k.push((acik.into(), 0));
        }
        let yer: HashMap<&str, usize> = self.duzen.iter().enumerate().map(|(i, x)| (x.0.as_str(), i)).collect();
        // Varsayılan hep ilk; kararlı sıralama: kalanlar yerinde.
        k.sort_by_key(|x| (self.varsayilan.as_deref() != Some(x.0.as_str()), yer.get(x.0.as_str()).copied().unwrap_or(usize::MAX)));
        k.push((COP.into(), self.notlar.values().filter(|n| n.silindi).count()));
        k
    }

    /// Varsayılan kategorinin adı (yoksa `None`).
    pub fn varsayilan(&self) -> Option<&str> {
        self.varsayilan.as_deref()
    }

    /// Açılışta seçilecek kategori: varsayılan, yalnız silinmemiş notu varsa (silinen ya da boşalan kategori düşer,
    /// `:geri` ile notlar dönünce geri gelir).
    pub fn varsayilan_acilis(&self) -> Option<&str> {
        let v = self.varsayilan.as_deref()?;
        self.notlar.values().any(|n| !n.silindi && n.kat == v).then_some(v)
    }

    /// Kategoriyi varsayılan yapar ve ilk sıraya alır; değiştiyse `true`.
    pub fn varsayilan_koy(&mut self, kat: &str, acik: &str) -> bool {
        if self.varsayilan.as_deref() == Some(kat) {
            return false;
        }
        self.duzeni_kur(acik);
        let satir = match self.duzen.iter().position(|x| x.0 == kat) {
            Some(i) => self.duzen.remove(i),
            None => (kat.into(), String::new()),
        };
        self.duzen.insert(0, satir);
        self.varsayilan = Some(kat.into());
        true
    }

    /// Varsayılanı kaldırır (sıra olduğu gibi kalır); değiştiyse `true`.
    pub fn varsayilan_kaldir(&mut self) -> bool {
        self.varsayilan.take().is_some()
    }

    /// Varsayılan kategori ilk sırada sabittir: onu ya da yanındakini onun üstüne taşıyan işlem yapılmaz.
    pub fn varsayilan_engeli(&self, kat: &str, sag: bool, acik: &str) -> bool {
        let Some(v) = self.varsayilan() else { return false };
        let g: Vec<String> = self.kategoriler(acik).into_iter().map(|x| x.0).collect();
        let Some(i) = g.iter().position(|x| x == kat) else { return false };
        let j = if sag { i.checked_add(1) } else { i.checked_sub(1) };
        g[i] == v || j.and_then(|j| g.get(j)).is_some_and(|x| x == v)
    }

    /// Kategorinin simgesi (yoksa boş).
    pub fn simge(&self, kat: &str) -> &str {
        self.duzen.iter().find(|x| x.0 == kat).map_or("", |x| x.1.as_str())
    }

    /// Görünen sırayı olduğu gibi listeye yazar: bir kategori taşınınca ya da simge alınca diğerleri yerinde kalır.
    fn duzeni_kur(&mut self, acik: &str) -> usize {
        let gorunen: Vec<String> = self.kategoriler(acik).into_iter().map(|x| x.0).filter(|k| k != COP).collect();
        let eski = std::mem::take(&mut self.duzen);
        let mut yeni: Vec<(String, String)> = gorunen
            .into_iter()
            .map(|k| {
                let s = eski.iter().find(|x| x.0 == k).map(|x| x.1.clone()).unwrap_or_default();
                (k, s)
            })
            .collect();
        let n = yeni.len();
        let kalan: Vec<_> = eski.into_iter().filter(|x| !yeni.iter().any(|y| y.0 == x.0)).collect();
        yeni.extend(kalan);
        self.duzen = yeni;
        n
    }

    /// Kategoriyi görünen sırada bir adım sola ya da sağa alır; sıra değiştiyse `true`.
    pub fn tasi(&mut self, kat: &str, sag: bool, acik: &str) -> bool {
        if self.varsayilan_engeli(kat, sag, acik) {
            return false;
        }
        let n = self.duzeni_kur(acik);
        let Some(i) = self.duzen.iter().position(|x| x.0 == kat).filter(|i| *i < n) else { return false };
        let Some(j) = (if sag { i.checked_add(1) } else { i.checked_sub(1) }).filter(|j| *j < n) else { return false };
        self.duzen.swap(i, j);
        true
    }

    /// Kategorinin simgesini koyar (boş: kaldırır); değiştiyse `true`.
    pub fn simge_koy(&mut self, kat: &str, simge: &str, acik: &str) -> bool {
        if self.simge(kat) == simge {
            return false;
        }
        self.duzeni_kur(acik);
        match self.duzen.iter_mut().find(|x| x.0 == kat) {
            Some(x) => x.1 = simge.into(),
            None => self.duzen.push((kat.into(), simge.into())),
        }
        true
    }

    /// `:ad`: sıra ve simge yeni ada geçer; yeni ad zaten varsa onun yeri kalır, simgesi yoksa eskisininki alınır.
    /// Eski ad listede hemen arkasında kalır: `:geri` notları eski ada döndürünce yeri ve simgesi de geri gelir.
    pub fn ad_degis(&mut self, eski: &str, yeni: &str) -> bool {
        let Some(i) = self.duzen.iter().position(|x| x.0 == eski).filter(|_| eski != yeni) else { return false };
        let simge = self.duzen[i].1.clone();
        if self.varsayilan.as_deref() == Some(eski) {
            self.varsayilan = Some(yeni.into());
        }
        match self.duzen.iter().position(|x| x.0 == yeni) {
            Some(j) => {
                if self.duzen[j].1.is_empty() {
                    self.duzen[j].1 = simge;
                }
            }
            None => self.duzen.insert(i, (yeni.into(), simge)),
        }
        true
    }

    /// Diske yazılacak `kategoriler.txt`. Notu kalmayan kategori, geri alınabilsin diye yerini ve simgesini korur;
    /// liste 100 satırı aşınca en sondaki notsuz kategoriler düşer.
    pub fn duzen_bayt(&mut self, acik: &str) -> Vec<u8> {
        const SINIR: usize = 100;
        let var: HashSet<&str> = self.notlar.values().map(|n| n.kat.as_str()).collect();
        // Hiç notu kalmamış (çöp boşaltılmış) varsayılan kendiliğinden düşer.
        if self.varsayilan.as_deref().is_some_and(|v| v != acik && !var.contains(v)) {
            self.varsayilan = None;
        }
        let mut fazla = self.duzen.len().saturating_sub(SINIR);
        for i in (0..self.duzen.len()).rev() {
            if fazla == 0 {
                break;
            }
            let k = self.duzen[i].0.as_str();
            if k != acik && !var.contains(k) {
                self.duzen.remove(i);
                fazla -= 1;
            }
        }
        let v = self.varsayilan.as_deref();
        let satir = |(k, s): &(String, String)| {
            format!("{}\t{}{}\n", kacir(k), kacir(s), if v == Some(k.as_str()) { "\t1" } else { "" })
        };
        self.duzen.iter().map(satir).collect::<String>().into_bytes()
    }
}

/// Aramada büyük/küçük harf ve Türkçe işaret farkı gözetilmez.
pub fn sade(s: &str) -> String {
    let harf = |c| match c {
        'ı' | 'î' => 'i',
        'ş' => 's',
        'ğ' => 'g',
        'ç' => 'c',
        'ö' => 'o',
        'ü' | 'û' => 'u',
        'â' => 'a',
        c => c,
    };
    s.to_lowercase().chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).map(harf).collect()
}

pub fn an(id: i64) -> String {
    let yerel = |t: Timestamp| t.to_zoned_datetime(TimeZone::system());
    let z = yerel(Timestamp::from_millisecond(id).unwrap_or_default());
    let bugun = z.date() == yerel(Timestamp::now()).date();
    z.strftime(if bugun { "%H:%M" } else { "%d.%m.%Y %H:%M" }).to_string()
}

/// Aranan sözcüklerin metindeki bayt aralıkları (Türkçe işaret farkı gözetmeden).
fn araliklar(metin: &str, kelimeler: &[String]) -> Vec<(usize, usize)> {
    if kelimeler.iter().all(String::is_empty) {
        return Vec::new();
    }
    let mut harf: Vec<(char, usize, usize)> = Vec::new();
    for (i, c) in metin.char_indices() {
        for s in sade(c.encode_utf8(&mut [0; 4])).chars() {
            harf.push((s, i, i + c.len_utf8()));
        }
    }
    let duz: Vec<char> = harf.iter().map(|x| x.0).collect();
    let mut o: Vec<(usize, usize)> = Vec::new();
    for k in kelimeler {
        let k: Vec<char> = k.chars().collect();
        let mut i = 0;
        while !k.is_empty() && i + k.len() <= duz.len() {
            if duz[i..i + k.len()] == k[..] {
                o.push((harf[i].1, harf[i + k.len() - 1].2));
                i += k.len();
            } else {
                i += 1;
            }
        }
    }
    o.sort_unstable();
    let mut b: Vec<(usize, usize)> = Vec::new();
    for x in o {
        match b.last_mut() {
            Some(s) if x.0 <= s.1 => s.1 = s.1.max(x.1),
            _ => b.push(x),
        }
    }
    b
}

/// Sözcüğün ilk beş harfi: Türkçe eklerden bağımsız kaba eşleşme.
fn kok(w: &str) -> String {
    w.chars().take(5).collect()
}

pub use cekirdek::*;
