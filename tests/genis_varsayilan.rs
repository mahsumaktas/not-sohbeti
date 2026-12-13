//! Geniş balon ve varsayılan kategori: biçimli not `genis` kartıdır (kısa düz not değil); varsayılan kategori ilk
//! sekmede durur, `kategoriler.txt` üçüncü sütunuyla saklanır ve kapat-aç sonrası açılışta seçilir.
//! Yalnız geçici dizin kullanılır; pencere açılmaz.
#![allow(clippy::unwrap_used)]
use not_sohbeti::gorunum::{Ekran, Oge, Satir};
use not_sohbeti::{Etki, KatIslem, M, TUMU, U};
use std::{fs, path::Path};
use tempfile::tempdir;

fn gonder(u: &mut U, m: M) -> Vec<Etki> {
    let e = u.guncelle(m);
    u.arkayi_yurut(e)
}

fn gir(u: &mut U, s: &str) {
    gonder(u, M::Yaz(s.into()));
    gonder(u, M::Gonder);
}

fn islem(u: &mut U, k: &str, i: KatIslem) {
    gonder(u, M::KatIslem(k.into(), i));
}

/// Notlar, Ev, B, C kategorileri (ilk not sırasıyla); son not C'de, yani varsayılan yokken açılış C'dir.
fn kur(dizin: &Path) -> U {
    let mut u = U::yeni(dizin);
    gir(&mut u, "genel");
    for k in ["Ev", "B", "C"] {
        gir(&mut u, &format!("#{k}"));
        gir(&mut u, &format!("{}1", k.to_lowercase()));
    }
    u
}

fn adlar(u: &U) -> Vec<String> {
    let Ekran::Ana(a) = u.gorunum() else { unreachable!("ana ekran bekleniyordu") };
    a.sekmeler.iter().map(|s| s.ad.clone()).collect()
}

fn secili(u: &U) -> String {
    let Ekran::Ana(a) = u.gorunum() else { unreachable!("ana ekran bekleniyordu") };
    a.sekmeler.iter().find(|s| s.secili).map(|s| s.ad.clone()).unwrap_or_default()
}

fn varsayilan(u: &U) -> Option<String> {
    let Ekran::Ana(a) = u.gorunum() else { unreachable!("ana ekran bekleniyordu") };
    a.sekmeler.iter().find(|s| s.varsayilan).map(|s| s.ad.clone())
}

fn dosya(t: &Path) -> String {
    fs::read_to_string(t.join("kategoriler.txt")).unwrap()
}

#[test]
fn varsayilan_yap_sekmeyi_one_alir_dosyaya_yazilir_ve_kaldirilir() {
    let t = tempdir().unwrap();
    let mut u = kur(t.path());
    assert_eq!(adlar(&u), [TUMU, "Notlar", "Ev", "B", "C"]);
    assert_eq!(varsayilan(&u), None);

    islem(&mut u, "B", KatIslem::Varsayilan);
    assert_eq!(adlar(&u), [TUMU, "B", "Notlar", "Ev", "C"]);
    assert_eq!((secili(&u), varsayilan(&u)), ("B".into(), Some("B".into())));
    assert_eq!(dosya(t.path()), "B\t\t1\nNotlar\t\nEv\t\nC\t\n");

    // Başka kategori varsayılan olunca öncekinin işareti düşer; yeni varsayılan Tümü'nden sonra ilk gelir.
    islem(&mut u, "C", KatIslem::Varsayilan);
    assert_eq!(adlar(&u), [TUMU, "C", "B", "Notlar", "Ev"]);
    assert_eq!(varsayilan(&u), Some("C".into()));
    assert_eq!(dosya(t.path()), "C\t\t1\nB\t\nNotlar\t\nEv\t\n");

    // Varsayılan ilk sırada sabittir: ne kendisi ne yanındaki onun üstüne taşınır.
    islem(&mut u, "B", KatIslem::Sol);
    assert_eq!(adlar(&u), [TUMU, "C", "B", "Notlar", "Ev"]);
    assert!(u.var("Varsayılan kategori hep ilk"));
    islem(&mut u, "C", KatIslem::Sag);
    assert_eq!(adlar(&u), [TUMU, "C", "B", "Notlar", "Ev"]);
    islem(&mut u, "Notlar", KatIslem::Sol);
    assert_eq!(adlar(&u), [TUMU, "C", "Notlar", "B", "Ev"]);

    // Kaldır: işaret düşer, sıra olduğu gibi kalır.
    islem(&mut u, "C", KatIslem::Varsayilan);
    assert_eq!(varsayilan(&u), None);
    assert_eq!(adlar(&u), [TUMU, "C", "Notlar", "B", "Ev"]);
    assert_eq!(dosya(t.path()), "C\t\nNotlar\t\nB\t\nEv\t\n");
}

#[test]
fn kapat_ac_sonrasi_acilista_varsayilan_secilidir() {
    let t = tempdir().unwrap();
    let mut u = kur(t.path());
    assert_eq!(secili(&u), "C");
    islem(&mut u, "B", KatIslem::Varsayilan);
    gonder(&mut u, M::Sekme("Ev".into()));
    drop(u);

    let mut u = U::yeni(t.path());
    assert_eq!(secili(&u), "B");
    assert_eq!(adlar(&u), [TUMU, "B", "Notlar", "Ev", "C"]);
    assert_eq!(varsayilan(&u), Some("B".into()));

    // Ad değişince varsayılan adla birlikte gider.
    gir(&mut u, ":ad Beta");
    assert_eq!(adlar(&u)[..3], [TUMU, "Beta", "Notlar"]);
    assert_eq!(varsayilan(&u), Some("Beta".into()));
    assert!(dosya(t.path()).starts_with("Beta\t\t1\n"));
    drop(u);
    let mut u = U::yeni(t.path());
    assert_eq!((secili(&u), varsayilan(&u)), ("Beta".into(), Some("Beta".into())));

    // Silinince varsayılan düşer (sekme yok, açılış son nota döner); `:geri` ile geri gelir.
    islem(&mut u, "Beta", KatIslem::Sil);
    gonder(&mut u, M::Sekme(TUMU.into()));
    assert_eq!(adlar(&u), [TUMU, "Notlar", "Ev", "C"]);
    assert_eq!(varsayilan(&u), None);
    gir(&mut u, ":geri");
    assert_eq!(adlar(&u)[..3], [TUMU, "Beta", "Notlar"]);
    assert_eq!(varsayilan(&u), Some("Beta".into()));
    drop(u);
    assert_eq!(secili(&U::yeni(t.path())), "Beta");
}

#[test]
fn eski_iki_sutunlu_dosya_aynen_okunur_ve_bozuk_isaret_atlanir() {
    let t = tempdir().unwrap();
    drop(kur(t.path()));
    let dosya = t.path().join("kategoriler.txt");

    fs::write(&dosya, "C\t\nEv\t🛒\n").unwrap();
    let u = U::yeni(t.path());
    assert_eq!(adlar(&u), [TUMU, "C", "Ev", "Notlar", "B"]);
    assert_eq!((secili(&u), varsayilan(&u)), ("C".into(), None));
    drop(u); // aynı dizin aynı anda tek defterde açık olur

    // Üçüncü sütun yalnız `1` olabilir; ilk işaretli satır kazanır; sırada ilk olmasa da başa alınır.
    fs::write(&dosya, "C\t\nEv\t🛒\t1\nB\t\t1\nNotlar\t\tx\nYok\t\t1\n").unwrap();
    let u = U::yeni(t.path());
    assert_eq!(adlar(&u), [TUMU, "Ev", "C", "B", "Notlar"]);
    assert_eq!((secili(&u), varsayilan(&u)), ("Ev".into(), Some("Ev".into())));
    drop(u);

    // Notu olmayan varsayılan açılışı ve sekmeleri bozmaz.
    fs::write(&dosya, "Yok\t\t1\nEv\t\n").unwrap();
    let u = U::yeni(t.path());
    assert_eq!(adlar(&u), [TUMU, "Ev", "Notlar", "B", "C"]);
    assert_eq!(secili(&u), "C");
}

const MD: &str = "## Rapor\n\n| Gösterge | Sonuç |\n|---|---|\n| Satış | 120 |\n| Maliyet | 80 |\n\n- bir\n- iki";

#[test]
fn bicimli_not_genis_kart_kisa_duz_not_icerik_kadar() {
    let t = tempdir().unwrap();
    let mut u = U::yeni(t.path());
    gir(&mut u, "kısa sohbet notu");
    let e = u.guncelle(M::Pano(Some(MD.into())));
    drop(u.arkayi_yurut(e));
    let Ekran::Ana(a) = u.gorunum() else { unreachable!("ana ekran bekleniyordu") };
    let balonlar: Vec<_> = a.ogeler.iter().filter_map(|o| if let Oge::Not { balon, .. } = o { Some(balon) } else { None }).collect();
    assert_eq!(balonlar.len(), 2);
    assert!(!balonlar[0].genis, "kısa düz not genişlemez");
    assert!(balonlar[1].genis, "biçimli not kullanılabilir genişliğe yayılır");
    assert!(balonlar[1].govde.iter().any(|s| matches!(s, Satir::Tablo(t) if t.len() == 3)));
}

#[test]
fn silinen_varsayilan_kapat_ac_sonrasi_acilisi_bozmaz() {
    let t = tempdir().unwrap();
    let mut u = kur(t.path());
    islem(&mut u, "B", KatIslem::Varsayilan);
    islem(&mut u, "B", KatIslem::Sil);
    drop(u);
    let u = U::yeni(t.path());
    assert_eq!(adlar(&u), [TUMU, "Notlar", "Ev", "C"]);
    assert_eq!((secili(&u), varsayilan(&u)), ("C".into(), None));
}

#[test]
fn ad_geri_alininca_varsayilan_eski_ada_doner_bosaltinca_dosyadan_duser() {
    let t = tempdir().unwrap();
    let mut u = kur(t.path());
    islem(&mut u, "B", KatIslem::Varsayilan);
    gonder(&mut u, M::Sekme("B".into()));
    gir(&mut u, ":ad Beta");
    assert_eq!(varsayilan(&u).as_deref(), Some("Beta"));
    gir(&mut u, ":geri");
    assert_eq!(varsayilan(&u).as_deref(), Some("B"));
    assert!(dosya(t.path()).lines().any(|l| l == "B\t\t1"), "{}", dosya(t.path()));

    // Silinen varsayılanın notları çöpten de kalkınca işaret dosyadan hemen düşer.
    islem(&mut u, "B", KatIslem::Sil);
    gonder(&mut u, M::Sekme(TUMU.into()));
    gir(&mut u, ":bosalt");
    assert!(!dosya(t.path()).lines().any(|l| l.ends_with("\t1")), "{}", dosya(t.path()));
}
