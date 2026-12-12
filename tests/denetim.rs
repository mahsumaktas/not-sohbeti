//! İncelemedeki (GPT-6.3 Astra, 12 Ara 2026) bulguları tekrarlayan denetimler: beklenen güvenli davranışı sınar.
//! Gerçek uygulama verisi, anahtar, bildirim, pano ve doğrulama istemi kullanılmaz.
#![allow(clippy::unwrap_used)]
use not_sohbeti::{Ai, Arka, Defter, Etki, GIZLI_NOT, M, U, parca, yurut};
use std::{fs, path::Path, time::Instant};
use tempfile::{TempDir, tempdir};

fn ac(model: &str) -> (TempDir, U) {
    let t = tempdir().unwrap();
    if !model.is_empty() {
        fs::write(t.path().join("zeka.txt"), format!("acik=1\nsaglayici={model}\nmodel=ornek\noneri=1\n")).unwrap();
    }
    let u = U::yeni(t.path());
    assert!(u.defter.is_ok());
    (t, u)
}
fn gir(u: &mut U, s: &str) -> Vec<Etki> {
    u.guncelle(M::Yaz(s.into()));
    let e = u.guncelle(M::Gonder);
    u.arkayi_yurut(e)
}
fn id(u: &U) -> i64 {
    *u.defter.as_ref().unwrap().notlar.keys().next_back().unwrap()
}
fn goster(u: &mut U, no: usize) {
    let i = id(u);
    assert!(matches!(u.guncelle(M::Goster(i, no)).as_slice(), [Etki::Dogrula(_, _)]));
    u.guncelle(M::Dogrulandi(i, no, true));
}
fn oku(d: &Path) -> String {
    let yol = fs::read_dir(d).unwrap().next().unwrap().unwrap().path();
    fs::read_to_string(yol).unwrap()
}
fn ham(e: &[Etki], aranan: &str) -> bool {
    e.iter().any(|e| matches!(e, Etki::Ai{soru,..} if soru.contains(aranan)))
}
/// Modele giden istem (yoksa boş).
fn istem(e: &[Etki]) -> String {
    e.iter()
        .find_map(|e| match e {
            Etki::Ai { soru, .. } => Some(soru.clone()),
            _ => None,
        })
        .unwrap_or_default()
}
fn gunluk(k: &Path, b: &[u8]) -> Defter {
    fs::write(k.join("notlar.txt"), b).unwrap();
    Defter::ac(k).unwrap()
}
#[test]
fn a01_kategori_adi_kilidi_kaldirmamali() {
    let (_t, mut u) = ac("");
    gir(&mut u, "#gizli");
    gir(&mut u, "KilitliOrnek");
    assert!(!u.var("KilitliOrnek"));
    gir(&mut u, ":ad Acik");
    let e = gir(&mut u, ":kopyala");
    assert!(!e.iter().any(|x| matches!(x,Etki::Kopya(s) if s.contains("KilitliOrnek"))));
}
#[test]
fn a02_otomatik_oneri_gizliyi_atlamali() {
    let (_t, mut u) = ac("ollama");
    gir(&mut u, "#gizli");
    assert!(!ham(&gir(&mut u, "KilitliOrnekYazi"), "KilitliOrnekYazi"));
}
#[test]
fn a03_serit_maskeli_olmali() {
    let (_t, mut u) = ac("");
    gir(&mut u, "Şifre: OrnekBir");
    assert!(!u.var("OrnekBir"));
    u.guncelle(M::Serit);
    assert!(!u.var("OrnekBir"));
}
#[test]
fn a04_markdown_maskeli_olmali() {
    let (t, mut u) = ac("");
    gir(&mut u, "Şifre: OrnekBir");
    gir(&mut u, ":disa-aktar");
    assert!(!fs::read_to_string(t.path().join("Not Sohbeti.md")).unwrap().contains("OrnekBir"));
}
#[test]
fn a05_arama_sirri_bulmamali() {
    let (_t, mut u) = ac("");
    gir(&mut u, "Şifre: OrnekBir");
    u.guncelle(M::Yaz("?ornekbir".into()));
    assert!(u.var("0 eşleşme"));
}
#[test]
fn a06_madde_ve_kod_maskeli_olmali() {
    let (_t, mut u) = ac("");
    let not = "- [ ] PIN: OrnekBir\n\x60\x60\x60\nŞifre: OrnekIki\n\x60\x60\x60";
    assert!(!parca::maskele(not, |_| false).contains("Ornek"));
    gir(&mut u, not);
    assert_eq!((u.var("OrnekBir"), u.var("OrnekIki")), (false, false));
}
#[test]
fn a07_bir_satir_tum_notu_acmamali() {
    let (_t, mut u) = ac("");
    gir(&mut u, "pin: OrnekBir\nparola: OrnekIki");
    goster(&mut u, 0);
    assert!(u.var("OrnekBir") && !u.var("OrnekIki"));
    assert!(!gir(&mut u, ":kopyala").iter().any(|x| matches!(x, Etki::Kopya(s) if s.contains("OrnekIki"))));
}
#[test]
fn a08_gecmis_yedegi_dogrulama_istemeli() {
    let (t, mut u) = ac("");
    gir(&mut u, "Şifre: OrnekBir");
    goster(&mut u, 0);
    gir(&mut u, ":duzenle");
    gir(&mut u, "genel bilgi");
    drop(u);
    let mut u = U::yeni(t.path());
    let y = t.path().join("dis");
    gir(&mut u, &format!(":yedekle {}", y.display()));
    assert!(!y.exists() || !oku(&y).contains("OrnekBir"));
}
#[test]
fn a09_ayni_yol_onay_sayilmamali() {
    let (t, mut u) = ac("");
    gir(&mut u, "Şifre: OrnekBir");
    let y = t.path().join("dis");
    let komut = format!(":yedekle {}", y.display());
    assert!(gir(&mut u, &komut).iter().any(|x| matches!(x, Etki::Dogrula(..))));
    gir(&mut u, &komut);
    assert!(!y.exists() || !oku(&y).contains("OrnekBir"));
}
#[test]
fn a10_gec_dogrulama_kilidi_acmamali() {
    let (_t, mut u) = ac("");
    gir(&mut u, "Şifre: OrnekBir");
    let i = id(&u);
    u.guncelle(M::Goster(i, 0));
    u.guncelle(M::PencereKapandi);
    u.guncelle(M::Dogrulandi(i, 0, true));
    assert!(!u.var("OrnekBir"));
}
#[test]
fn a11_gizli_duzenleme_kapaninca_kalmamali() {
    let (_t, mut u) = ac("");
    gir(&mut u, "#gizli");
    gir(&mut u, "\\?KilitliOrnek");
    goster(&mut u, GIZLI_NOT);
    gir(&mut u, ":duzenle");
    u.guncelle(M::PencereKapandi);
    assert!(!u.taslak().contains("KilitliOrnek"));
}
#[test]
fn a12_duzenleme_bulut_sorgusu_olmamali() {
    let (_t, mut u) = ac("openai");
    gir(&mut u, "#gizli");
    gir(&mut u, "\\?KilitliOrnek");
    goster(&mut u, GIZLI_NOT);
    gir(&mut u, ":duzenle");
    assert!(!ham(&u.guncelle(M::Gonder), "KilitliOrnek"));
}
#[test]
fn a14_gunluk_birakilinca_acilmamali() {
    let (t, mut u) = ac("openai");
    gir(&mut u, "#gizli");
    gir(&mut u, "KilitliOrnek");
    let e = u.guncelle(M::Birak(vec![t.path().join("notlar.txt")]));
    u.arkayi_yurut(e);
    gir(&mut u, "#Tümü");
    let gorunur = u.var("KilitliOrnek");
    let bulut = ham(&gir(&mut u, ":sor Ornek"), "KilitliOrnek");
    assert_eq!((gorunur, bulut), (false, false));
}
#[test]
fn a15_soru_ve_sorgu_maskelenmeli() {
    let (_t, mut u) = ac("openai");
    let soru = ham(&gir(&mut u, ":sor şifre: OrnekBir"), "OrnekBir");
    let sorgu = ham(&gir(&mut u, "?pin: OrnekIki"), "OrnekIki");
    assert_eq!((soru, sorgu), (false, false));
}
#[test]
fn a16_altmis_dorduncu_satir_ayri_kilit() {
    let (_t, mut u) = ac("");
    gir(&mut u, "#gizli");
    gir(&mut u, &format!("{}PIN: OrnekBir", "x\n".repeat(63)));
    goster(&mut u, GIZLI_NOT);
    assert!(!u.var("OrnekBir"));
}
#[test]
fn a17_gizli_kategorinin_adi_bildirimde_olmamali() {
    let (_t, mut u) = ac("");
    gir(&mut u, "#gizli-KonuOrnegi");
    gir(&mut u, "KilitliOrnek");
    gir(&mut u, ":hatirlat -1 dk");
    let e = u.guncelle(M::Zil);
    assert!(e.iter().any(|x| matches!(x, Etki::Bildir(_,s) if !s.contains("KilitliOrnek"))));
    assert!(!e.iter().any(|x| matches!(x, Etki::Bildir(b,_) if b.contains("KonuOrnegi"))));
}
#[test]
fn a18_ilk_iki_nokta_sirri_acmamali() {
    let (_t, mut u) = ac("openai");
    gir(&mut u, "10:30 şifre: OrnekBir");
    gir(&mut u, ":hatirlat -1 dk");
    let menu = u.menu_etkisi().iter().any(|x| matches!(x,Etki::Menu(m) if m.join("").contains("OrnekBir")));
    let zil = u.guncelle(M::Zil).iter().any(|x| matches!(x, Etki::Bildir(_,s) if s.contains("OrnekBir")));
    let istem = ham(&gir(&mut u, ":duzelt"), "OrnekBir");
    assert_eq!((menu, zil, istem), (false, false, false));
}

#[test]
fn b01_kapatma_onay_degil() {
    let mut sonuc = Vec::new();
    for m in [M::Kapat, M::PencereKapandi] {
        let (t, mut u) = ac("openai");
        gir(&mut u, "asil");
        gir(&mut u, ":duzelt");
        u.guncelle(M::Ai(Ai::Bitti(Ok("oneri\n===\nozet".into()))));
        assert!(u.var("Notu güncelle"));
        u.guncelle(m);
        drop(u);
        let d = Defter::ac(t.path()).unwrap();
        sonuc.push(d.notlar.values().next().unwrap().metin.clone());
    }
    assert_eq!(sonuc, ["asil", "asil"]);
}
#[test]
fn b02_duzenlenen_metin_komut_degil() {
    let (t, mut u) = ac("");
    gir(&mut u, "onceki");
    gir(&mut u, ":sil");
    u.guncelle(M::MetinEkle(":bosalt".into()));
    gir(&mut u, ":duzenle");
    assert_eq!(u.taslak(), ":bosalt");
    u.guncelle(M::Gonder);
    assert!(fs::read_to_string(t.path().join("notlar.txt")).unwrap().contains("onceki"));
}
#[test]
fn b03_kategori_gecisinde_secim_sifirlanmali() {
    let (_t, mut u) = ac("");
    gir(&mut u, "#Bir");
    gir(&mut u, "ilk");
    let i = id(&u);
    gir(&mut u, "#Iki");
    gir(&mut u, "son");
    gir(&mut u, "#Bir");
    u.guncelle(M::Sec(i));
    gir(&mut u, "#Iki");
    gir(&mut u, ":sil");
    assert!(!u.defter.as_ref().unwrap().notlar[&i].silindi);
}
#[test]
fn b04_bosalt_zaman_gecmisini_temizlemeli() {
    let (t, mut u) = ac("");
    gir(&mut u, "onceki");
    let i = id(&u);
    gir(&mut u, ":sil");
    gir(&mut u, ":zaman");
    gir(&mut u, ":bosalt");
    assert!(!fs::read_to_string(t.path().join("notlar.txt")).unwrap().contains("onceki"));
    u.guncelle(M::Sar(1));
    if u.var("onceki") {
        u.guncelle(M::Dondur(i));
    }
    drop(u);
    assert!(!Defter::ac(t.path()).unwrap().notlar.contains_key(&i));
}
/// Eski biçimdeki (işlem başlıksız) günlükte hangi satırların birlikte yazıldığı bilinemez; bu yüzden toplu kayıt
/// uygulamanın yazdığı günlükte sınanır: `:katsil` iki kaydı tek işlemde yazar, son kayıt yarım kalır.
#[test]
fn b05_yarim_toplu_kayit_tek_islem_olmali() {
    let (t, mut u) = ac("");
    gir(&mut u, "bir");
    gir(&mut u, "iki");
    gir(&mut u, ":katsil");
    drop(u);
    let yol = t.path().join("notlar.txt");
    let b = fs::read(&yol).unwrap();
    fs::write(&yol, &b[..b.len() - 2]).unwrap();
    let d = Defter::ac(t.path()).unwrap();
    let silindi: Vec<bool> = d.notlar.values().map(|n| n.silindi).collect();
    assert_eq!(silindi, [false, false]);
}
#[test]
fn b06_bozuk_utf8_saglam_surumu_ezmemeli() {
    let t = tempdir().unwrap();
    let mut d = gunluk(t.path(), b"\n1\t0\tK\tsaglam\t\n1\t0\tK\ta\xffb\t");
    let M::Bosaltildi(r) = yurut(d.bosalt().unwrap()) else { unreachable!() };
    d.bosalt_bitir(r).unwrap();
    drop(d);
    assert_eq!(Defter::ac(t.path()).unwrap().notlar[&1].metin, "saglam");
}
#[test]
fn b07_yedek_hatasi_acilisi_engellememeli() {
    let b = b"\n1\t0\tK\tsaglam\t";
    let s = tempdir().unwrap();
    fs::write(s.path().join("notlar.txt"), b).unwrap();
    for i in 0..7 {
        fs::create_dir_all(s.path().join(format!("yedekler/{i}.txt"))).unwrap();
    }
    let mut u = U::yeni(s.path());
    let e = u.guncelle(M::Yaz(String::new()));
    u.arkayi_yurut(e);
    assert!(u.var("saglam") && u.var("Diske yazılamadı"), "{:?}", u.metinler());
}
#[test]
fn b08_geri_zil_tarafindan_ezilmemeli() {
    let (_t, mut u) = ac("");
    gir(&mut u, "alarm");
    gir(&mut u, ":hatirlat -1 dk");
    gir(&mut u, "diger");
    gir(&mut u, ":sil");
    u.guncelle(M::Zil);
    gir(&mut u, ":geri");
    assert!(u.var("diger"));
}
#[test]
fn b09_yeni_surum_eski_ai_kartiyla_ezilmemeli() {
    let (_t, mut u) = ac("openai");
    gir(&mut u, "ilk");
    gir(&mut u, ":duzelt");
    gir(&mut u, ":duzenle");
    gir(&mut u, "yeni");
    u.guncelle(M::Ai(Ai::Bitti(Ok("eskiden uretilmis".into()))));
    if u.var("Notu güncelle") {
        u.guncelle(M::AiUygula(false));
    }
    assert_eq!(u.defter.as_ref().unwrap().notlar[&id(&u)].metin, "yeni");
}
#[test]
fn b10_sabit_tiklamasi_taslagi_korumali() {
    let (_t, mut u) = ac("");
    gir(&mut u, "sabit");
    gir(&mut u, ":sabitle");
    u.guncelle(M::Yaz("bitmemis".into()));
    u.guncelle(M::Git(id(&u)));
    assert_eq!(u.taslak(), "bitmemis");
}
#[test]
fn b11_isaret_yalniz_ilk_kutuyu_degistirmeli() {
    assert_eq!(parca::isaretle("- [x] kod [X]", 0), "- [ ] kod [X]");
}
#[test]
fn b12_yedek_ayni_saniyede_ezilmemeli() {
    let (t, mut u) = ac("");
    gir(&mut u, "bir");
    let d = u.defter.as_ref().unwrap();
    let k = t.path().join("dis");
    let mut yollar = std::collections::HashSet::new();
    for _ in 0..3 {
        let M::Dosya(_, Ok(y)) = yurut(d.yedekle(&k).unwrap()) else { unreachable!() };
        yollar.insert(y);
    }
    assert_eq!(yollar.len(), 3);
}
#[test]
fn c01_gecersiz_saat_panik_olmamali() {
    let (_t, mut u) = ac("");
    gir(&mut u, "randevu");
    gir(&mut u, ":hatirlat 25:70");
    assert!(u.var("Zaman anlaşılmadı"));
}
#[test]
fn c02_buyuk_dakika_panik_olmamali() {
    assert!(parca::zaman_coz("10518456961 dk", &parca::simdi()).is_none());
}
#[test]
fn c03_bozuk_tekrar_panik_olmamali() {
    let t = tempdir().unwrap();
    fs::write(t.path().join("notlar.txt"), b"\n1\t0;1;gun:25:0\tK\trandevu\t").unwrap();
    let mut u = U::yeni(t.path());
    u.guncelle(M::Zil);
    assert_eq!(u.defter.as_ref().unwrap().notlar[&1].metin, "randevu");
}
#[test]
fn c04_modelin_gecersiz_saati_panik_olmamali() {
    let (_t, mut u) = ac("ollama");
    assert!(!istem(&gir(&mut u, "yarin bir randevu olacak")).is_empty());
    u.guncelle(M::Ai(Ai::Bitti(Ok(r#"{"hatirlat":"2027-02-12 25:30"}"#.into()))));
}
#[test]
fn c05_erken_zil_tekrar_kurulmali() {
    let (_t, mut u) = ac("");
    gir(&mut u, "randevu");
    assert!(gir(&mut u, ":hatirlat +120 dk").iter().any(|e| matches!(e, Etki::Zil(Some(_)))));
    assert!(u.guncelle(M::Zil).iter().any(|e| matches!(e, Etki::Zil(Some(_)))));
}
#[test]
fn c07_gec_anlam_yeni_sorguyu_ezmemeli() {
    let (_t, mut u) = ac("openai");
    gir(&mut u, "kahve");
    gir(&mut u, "kitap");
    gir(&mut u, "?içecek");
    u.guncelle(M::Yaz("?kitap".into()));
    u.guncelle(M::Ai(Ai::Bitti(Ok(r#"{"kelimeler":["kahve"]}"#.into()))));
    assert!(!u.var("kahve"));
}
#[test]
fn g01_martinin_ayi_olmamali() {
    assert!(parca::donem("martı fotoğrafı", &parca::simdi()).is_none());
}
#[test]
fn g02_koddaki_madde_sayilmamali() {
    assert_eq!(parca::sayac("\x60\x60\x60\n- [ ] ornek\n\x60\x60\x60"), (0, 0));
}
#[test]
fn g04_nikah_ve_tarih_kelimeleri() {
    assert!(parca::donem("nişan hazırlığı", &parca::simdi()).is_none());
}
#[test]
fn kontrol_eski_bicim_ve_yarim_son() {
    let t = tempdir().unwrap();
    let d = gunluk(t.path(), b"\n1\t2;123\tK\tsaglam\t\n2\t0\tK\tikinci\t\n1\t0\tK\tyarim");
    assert!(d.notlar[&1].sabit);
    assert_eq!(d.notlar[&1].hatirlat, Some(123));
    assert_eq!(d.notlar[&1].metin, "saglam");
    assert_eq!(d.notlar[&2].metin, "ikinci");
}
#[test]
fn kontrol_bulut_normal_not_filtreleri() {
    let (_t, mut u) = ac("openai");
    gir(&mut u, "#gizli");
    gir(&mut u, "KilitliOrnek");
    gir(&mut u, "#Genel");
    gir(&mut u, "Şifre: OrnekBir");
    gir(&mut u, "#Tümü");
    // Bulutta eşleşmeyen soru hiç not göndermez (A18); maskeyi görmek için şifre notuyla eşleşen soru sorulur.
    assert!(istem(&gir(&mut u, ":sor bilgi")).is_empty());
    let s = istem(&gir(&mut u, ":sor şifre"));
    assert!(s.contains("[gizli]") && !s.contains("KilitliOrnek") && !s.contains("OrnekBir"));
}
#[test]
fn kontrol_bosta_yoklama_yok() {
    let (_t, mut u) = ac("");
    assert!(matches!(u.basla().as_slice(), [Etki::Odak]));
    for _ in 0..10 {
        assert!(u.guncelle(M::Yaz(String::new())).is_empty());
    }
}
#[test]
fn kontrol_gorunum_suresi() {
    let t = tempdir().unwrap();
    let not = "a".repeat(1024 * 1024);
    let b = format!("\n1\t0\tNotlar\t{not}\t");
    fs::write(t.path().join("notlar.txt"), b).unwrap();
    let u = U::yeni(t.path());
    for _ in 0..3 {
        let bas = Instant::now();
        std::hint::black_box(u.gorunum());
        println!("1 MiB düz not, boş sorgu, gorunum = {:?}", bas.elapsed());
    }
}

#[test]
fn g07_anlamsal_sabit_ornek() {
    let (_t, mut u) = ac("openai");
    gir(&mut u, "Elektrik faturası ödendi");
    gir(&mut u, "Apartman aidatı yatırıldı");
    gir(&mut u, "Kitap listesi");
    assert!(ham(&gir(&mut u, "?ev giderleri"), "ev giderleri"));
    u.guncelle(M::Ai(Ai::Bitti(Ok(r#"{"kelimeler":["fatura","aidat","kira"]}"#.into()))));
    assert!(u.var("içinde 2 ilgili"), "{:?}", u.metinler());
    assert!(!u.var("Kitap listesi"));
}
#[test]
fn c03_okuma_arkada_normal_dosya_ve_butce() {
    let (t, mut u) = ac("");
    let dosyalar: Vec<_> = (0..20u8).map(|i| t.path().join(format!("{i:02}.txt"))).collect();
    for (i, y) in dosyalar.iter().enumerate() {
        fs::write(y, vec![b'a' + i as u8; 1 << 20]).unwrap();
    }
    let boru = t.path().join("boru.txt");
    assert!(std::process::Command::new("mkfifo").arg(&boru).status().unwrap().success());
    // Okuma çekirdekte değil, arka işte: arayüz bekletilmez.
    let e = u.guncelle(M::Birak(dosyalar));
    assert!(e.iter().any(|x| matches!(x, Etki::Arka(Arka::Oku(..)))));
    assert!(u.defter.as_ref().unwrap().notlar.is_empty());
    // 16 MiB bütçe: 16 dosya okunur, kalan 4'ü okunmaz.
    u.arkayi_yurut(e);
    assert!(u.var("16 not eklendi · atlanan: 16.txt …"), "{:?}", u.metinler());
    // FIFO açılırken beklenmez, normal dosya olmadığı için alınmaz.
    let bas = Instant::now();
    let e = u.guncelle(M::Birak(vec![boru]));
    u.arkayi_yurut(e);
    assert!(u.var("Eklenemedi: boru.txt") && bas.elapsed().as_secs() < 5, "{:?}", u.metinler());
}
