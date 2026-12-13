//! Uzun notu katla: 5 görünen satırdan uzun not ilk satırlarıyla katlı gelir, "devamı" açar, "daralt" kapatır; seçili,
//! düzenlenen ve eşleşmesi katlı kısımda kalan not açıktır; sayaç tüm maddeleri sayar. Yalnız geçici dizin kullanılır.
#![allow(clippy::unwrap_used)]
use not_sohbeti::gorunum::{Balon, Ekran, Katlama, Oge, satir_olcusu};
use not_sohbeti::{Etki, M, U};
use tempfile::tempdir;

fn gonder(u: &mut U, m: M) -> Vec<Etki> {
    let e = u.guncelle(m);
    u.arkayi_yurut(e)
}

fn gir(u: &mut U, s: &str) {
    gonder(u, M::Yaz(s.into()));
    gonder(u, M::Gonder);
}

fn balonlar(u: &U) -> Vec<Balon> {
    let Ekran::Ana(a) = u.gorunum() else { unreachable!("ana ekran bekleniyordu") };
    a.ogeler
        .iter()
        .filter_map(|o| match o {
            Oge::Not { balon, .. } => Some(balon.clone()),
            _ => None,
        })
        .collect()
}

/// Tek notlu defter: görünen tek balon.
fn tek(metin: &str) -> (U, tempfile::TempDir) {
    let t = tempdir().unwrap();
    let mut u = U::yeni(t.path());
    gir(&mut u, metin);
    (u, t)
}

fn satirlar(n: usize) -> String {
    (1..=n).map(|i| format!("satır{i}")).collect::<Vec<_>>().join("\n")
}

fn gorunen(b: &Balon) -> usize {
    b.govde.iter().map(satir_olcusu).sum()
}

#[test]
fn uzun_not_katli_gelir_gorunen_ve_gizli_satir_sayisiyla() {
    let (u, _t) = tek(&satirlar(8));
    let b = &balonlar(&u)[0];
    assert_eq!(b.katla, Katlama::Katli(3));
    assert_eq!(gorunen(b), 5);
    assert!(u.metinler().contains(&"devamı".to_owned()));
}

#[test]
fn devami_acar_daralt_geri_kapatir() {
    let (mut u, _t) = tek(&satirlar(8));
    let id = balonlar(&u)[0].id;
    gonder(&mut u, M::Devami(id));
    let b = &balonlar(&u)[0];
    assert_eq!((b.katla, gorunen(b)), (Katlama::Acik, 8));
    assert!(u.metinler().contains(&"daralt".to_owned()));
    gonder(&mut u, M::Devami(id));
    let b = &balonlar(&u)[0];
    assert_eq!((b.katla, gorunen(b)), (Katlama::Katli(3), 5));
    assert!(u.metinler().contains(&"devamı".to_owned()));
}

#[test]
fn secili_not_acik_secim_kalkinca_yine_katli() {
    let (mut u, _t) = tek(&satirlar(8));
    let id = balonlar(&u)[0].id;
    gonder(&mut u, M::Sec(id));
    let b = &balonlar(&u)[0];
    assert_eq!((b.katla, gorunen(b), b.secili), (Katlama::Yok, 8, true));
    gonder(&mut u, M::Sec(id));
    assert_eq!(balonlar(&u)[0].katla, Katlama::Katli(3));
}

#[test]
fn duzenlenen_not_acik() {
    let (mut u, _t) = tek(&satirlar(8));
    let id = balonlar(&u)[0].id;
    gonder(&mut u, M::Sec(id));
    gonder(&mut u, M::Yaz(":duzenle".into()));
    gonder(&mut u, M::Gonder);
    assert_eq!(u.taslak(), satirlar(8));
    let b = &balonlar(&u)[0];
    assert_eq!((b.katla, gorunen(b)), (Katlama::Yok, 8));
}

#[test]
fn arama_katli_kisimdaysa_not_acik_gorunendeyse_katli_kalir() {
    let (mut u, _t) = tek(&format!("{}\nnadirsozcuk", satirlar(8)));
    gonder(&mut u, M::Yaz("?nadirsozcuk".into()));
    let b = &balonlar(&u)[0];
    assert_eq!((b.katla, gorunen(b)), (Katlama::Yok, 9));
    assert!(b.govde.iter().any(|s| matches!(s, not_sohbeti::gorunum::Satir::Duz(v) if !v.vurgu.is_empty())));
    // Eşleşme ilk 5 satırdaysa katlı kısım değişmez.
    gonder(&mut u, M::Yaz("?satir2".into()));
    let b = &balonlar(&u)[0];
    assert_eq!((b.katla, gorunen(b)), (Katlama::Katli(4), 5));
}

#[test]
fn kod_blogu_satirlari_sayilir_ve_katli_kodda_eslesme_notu_acar() {
    let (mut u, _t) = tek("baslik\n```\nk1\nk2\nk3\nnadirkod\nk5\n```");
    let b = &balonlar(&u)[0];
    // Başlık 1 + kod 5 satır: kod bloğu bölünmez, katlı kısma düşer.
    assert_eq!((b.katla, gorunen(b)), (Katlama::Katli(5), 1));
    gonder(&mut u, M::Yaz("?nadirkod".into()));
    let b = &balonlar(&u)[0];
    assert_eq!((b.katla, gorunen(b)), (Katlama::Yok, 6));
}

#[test]
fn kisa_not_katlanmaz() {
    let (u, _t) = tek(&satirlar(5));
    let b = &balonlar(&u)[0];
    assert_eq!((b.katla, gorunen(b)), (Katlama::Yok, 5));
    assert!(!u.metinler().iter().any(|m| m == "devamı" || m == "daralt"));
    let (u, _t) = tek("tek satır");
    assert_eq!(balonlar(&u)[0].katla, Katlama::Yok);
}

#[test]
fn sayac_katli_kisimdaki_maddeleri_de_sayar_ve_isaret_gizli_maddede_calisir() {
    let (mut u, _t) = tek("liste\n- [ ] a\n- [ ] b\n- [ ] c\n- [ ] d\n- [ ] e\n- [x] f\n- [ ] g");
    let b = &balonlar(&u)[0];
    assert_eq!(b.katla, Katlama::Katli(3));
    assert_eq!(b.sayac.as_deref(), Some("1/7 tamamlandı ·"));
    // Katlı kısımdaki madde (no 7) açıkken işaretlenir; sayaç katlıyken de doğru kalır.
    let id = b.id;
    gonder(&mut u, M::Isaret(id, 7));
    let b = &balonlar(&u)[0];
    assert_eq!((b.katla, b.sayac.as_deref()), (Katlama::Katli(3), Some("2/7 tamamlandı ·")));
}

#[test]
fn arama_katli_gizli_satirin_etiketinde_eslesince_not_acik() {
    let (mut u, _t) = tek(&format!("{}\nwifi şifre: abc12345", satirlar(7)));
    assert!(matches!(balonlar(&u)[0].katla, Katlama::Katli(_)));
    gonder(&mut u, M::Yaz("?wifi".into()));
    let b = balonlar(&u);
    assert_eq!(b.len(), 1);
    assert!(!matches!(b[0].katla, Katlama::Katli(_)), "{:?}", b[0].katla);
}
