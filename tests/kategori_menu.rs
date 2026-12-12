//! Kategori sekmesinin sağ tık menüsü: sıra, simge ve ad değişikliği `kategoriler.txt` ile kapat-aç sonrası korunur.
//! Yalnız geçici dizin kullanılır; pencere açılmaz, gerçek notlar dizinine dokunulmaz.
#![allow(clippy::unwrap_used)]
use not_sohbeti::gorunum::Ekran;
use not_sohbeti::{Etki, KatIslem, M, TUMU, U};
use std::{fs, os::unix::fs::PermissionsExt, path::Path};
use tempfile::tempdir;

fn gonder(u: &mut U, m: M) -> Vec<Etki> {
    let e = u.guncelle(m);
    u.arkayi_yurut(e)
}

fn gir(u: &mut U, s: &str) {
    gonder(u, M::Yaz(s.into()));
    gonder(u, M::Gonder);
}

fn islem(u: &mut U, k: &str, i: KatIslem) -> Vec<Etki> {
    gonder(u, M::KatIslem(k.into(), i))
}

/// Notlar, Ev, B, C kategorileri (ilk not sırasıyla), her birinde bir not.
fn kur(dizin: &Path) -> U {
    let mut u = U::yeni(dizin);
    gir(&mut u, "genel");
    for k in ["Ev", "B", "C"] {
        gir(&mut u, &format!("#{k}"));
        gir(&mut u, &format!("{}1", k.to_lowercase()));
    }
    u
}

/// Sekmelerin adları (Tümü dahil) ve görünen yazıları.
fn sekmeler(u: &U) -> (Vec<String>, Vec<String>) {
    let Ekran::Ana(a) = u.gorunum() else { unreachable!("ana ekran bekleniyordu") };
    (a.sekmeler.iter().map(|s| s.ad.clone()).collect(), a.sekmeler.iter().map(|s| s.etiket()).collect())
}

fn adlar(u: &U) -> Vec<String> {
    sekmeler(u).0
}

fn secili(u: &U) -> String {
    let Ekran::Ana(a) = u.gorunum() else { unreachable!("ana ekran bekleniyordu") };
    a.sekmeler.iter().find(|s| s.secili).map(|s| s.ad.clone()).unwrap_or_default()
}

#[test]
fn sira_simge_ve_ad_kapat_ac_sonrasi_korunur() {
    let t = tempdir().unwrap();
    let mut u = kur(t.path());
    assert_eq!(adlar(&u), [TUMU, "Notlar", "Ev", "B", "C"]);

    // Sola taşı: menü önce o kategoriye geçer; ⌘1-9 yeni sırayı izler.
    islem(&mut u, "C", KatIslem::Sol);
    assert_eq!(adlar(&u), [TUMU, "Notlar", "Ev", "C", "B"]);
    assert_eq!(secili(&u), "C");
    islem(&mut u, "Ev", KatIslem::Sag);
    assert_eq!(adlar(&u), [TUMU, "Notlar", "C", "Ev", "B"]);
    gonder(&mut u, M::KatNo(1));
    assert_eq!(secili(&u), "C");
    // Uçta taşıma sırayı değiştirmez, nedenini söyler.
    islem(&mut u, "Notlar", KatIslem::Sol);
    assert_eq!(adlar(&u), [TUMU, "Notlar", "C", "Ev", "B"]);
    assert!(u.var("Zaten en solda"));

    // Simge değiştir: satır `:simge ` ile dolar, emoji seçicisi istenir; simge sekmede adın önünde görünür.
    let e = islem(&mut u, "Ev", KatIslem::Simge);
    assert_eq!(u.taslak(), ":simge ");
    assert!(e.iter().any(|x| matches!(x, Etki::Palet)) && e.iter().any(|x| matches!(x, Etki::Odak)));
    gir(&mut u, ":simge 🛒");
    let (ad, etiket) = sekmeler(&u);
    assert_eq!(ad, [TUMU, "Notlar", "C", "Ev", "B"]); // ad saf kalır
    assert_eq!(etiket, [TUMU, "Notlar", "C", "🛒 Ev", "B"]);
    assert!(u.var("🛒 Ev"));

    // Yeniden adlandır: satır `:ad <ad>` ile dolar; sıra ve simge yeni ada geçer.
    islem(&mut u, "Ev", KatIslem::Ad);
    assert_eq!(u.taslak(), ":ad Ev");
    gir(&mut u, ":ad Alfa");
    assert_eq!(sekmeler(&u).1, [TUMU, "Notlar", "C", "🛒 Alfa", "B"]);
    // Yeniden adlandırma geri alınınca eski ad yerine ve simgesine döner.
    gir(&mut u, ":geri");
    gonder(&mut u, M::Sekme(TUMU.into()));
    assert_eq!(sekmeler(&u).1, [TUMU, "Notlar", "C", "🛒 Ev", "B"]);
    islem(&mut u, "Ev", KatIslem::Ad);
    gir(&mut u, ":ad Alfa");
    assert_eq!(sekmeler(&u).1, [TUMU, "Notlar", "C", "🛒 Alfa", "B"]);

    // Kapat-aç.
    drop(u);
    let mut u = U::yeni(t.path());
    assert_eq!(sekmeler(&u).1, [TUMU, "Notlar", "C", "🛒 Alfa", "B"]);
    let dosya = t.path().join("kategoriler.txt");
    assert_eq!(fs::read_to_string(&dosya).unwrap(), "Notlar\t\nC\t\nAlfa\t🛒\nEv\t🛒\nB\t\n"); // eski ad geri alma için durur
    assert_eq!(fs::metadata(&dosya).unwrap().permissions().mode() & 0o777, 0o600);
    // notlar.txt biçimi değişmez: kategori adları notların kendisinde.
    assert!(fs::read_to_string(t.path().join("notlar.txt")).unwrap().contains("\tAlfa\t"));

    // Sil: notlar çöpe gider, ileti geri almayı söyler; sıra geri alınca yerine döner.
    islem(&mut u, "C", KatIslem::Sil);
    assert!(u.var("1 not çöpe atıldı") && u.var(":geri"));
    gonder(&mut u, M::Sekme(TUMU.into())); // açık kategori boş da olsa sekmede durur; başka yere geçince düşer
    assert_eq!(adlar(&u), [TUMU, "Notlar", "Alfa", "B"]);
    gir(&mut u, ":geri");
    assert_eq!(adlar(&u), [TUMU, "Notlar", "C", "Alfa", "B"]);

    // Notu hiç kalmayan kategori sekmeden düşer; dosyada sona kayıp geri alma için durur.
    islem(&mut u, "C", KatIslem::Sil);
    gir(&mut u, ":bosalt");
    islem(&mut u, "B", KatIslem::Sol);
    assert_eq!(adlar(&u), [TUMU, "Notlar", "B", "Alfa"]);
    assert_eq!(fs::read_to_string(&dosya).unwrap(), "Notlar\t\nB\t\nAlfa\t🛒\nC\t\nEv\t🛒\n");
}

#[test]
fn tumu_ve_cop_menusu_yoktur_komutlar_hata_verir() {
    let t = tempdir().unwrap();
    let mut u = kur(t.path());
    for k in [TUMU, "🗑 Çöp"] {
        islem(&mut u, k, KatIslem::Sil);
        islem(&mut u, k, KatIslem::Sol);
    }
    assert_eq!(adlar(&u), [TUMU, "Notlar", "Ev", "B", "C"]);
    assert!(!t.path().join("kategoriler.txt").exists());

    gonder(&mut u, M::Sekme(TUMU.into()));
    gir(&mut u, ":simge 🛒");
    assert!(u.var("Önce bir kategoriye geç"));
    gonder(&mut u, M::Sekme("Ev".into()));
    gir(&mut u, ":simge iki kelime");
    assert!(u.var("tek bir emoji"));
    gir(&mut u, ":tasi yan");
    assert!(u.var("Yönü yaz"));
    gir(&mut u, ":tasi sağ"); // Türkçe harf farkı gözetilmez
    assert_eq!(adlar(&u), [TUMU, "Notlar", "B", "Ev", "C"]);
    gir(&mut u, ":simge 🛒");
    gir(&mut u, ":simge"); // boş: simgeyi kaldırır
    assert_eq!(sekmeler(&u).1, [TUMU, "Notlar", "B", "Ev", "C"]);
}

#[test]
fn dolu_yazma_satiri_menu_ile_ezilmez() {
    let t = tempdir().unwrap();
    let mut u = kur(t.path());
    gonder(&mut u, M::Yaz("yarım not".into()));
    let e = islem(&mut u, "Ev", KatIslem::Ad);
    assert_eq!(u.taslak(), "yarım not");
    assert!(u.var("Yazma satırı dolu"));
    assert!(!e.iter().any(|x| matches!(x, Etki::Palet)));
}

#[test]
fn bozuk_ya_da_eksik_kategori_dosyasi_ile_acilir() {
    let varsayilan = [TUMU, "Notlar", "Ev", "B", "C"];
    let dosya = |t: &Path| t.join("kategoriler.txt");

    // Dosya yok: eskisi gibi.
    let t = tempdir().unwrap();
    drop(kur(t.path()));
    assert_eq!(adlar(&U::yeni(t.path())), varsayilan);

    // Geçersiz UTF-8, aşırı büyük dosya ve dosya yerine klasör: yok sayılır, hata yok.
    fs::write(dosya(t.path()), [0xff, 0xfe, b'E', b'\t', 0xc3]).unwrap();
    assert_eq!(adlar(&U::yeni(t.path())), varsayilan);
    fs::write(dosya(t.path()), vec![b'x'; (1 << 20) + 1]).unwrap();
    assert_eq!(adlar(&U::yeni(t.path())), varsayilan);
    fs::remove_file(dosya(t.path())).unwrap();
    fs::create_dir(dosya(t.path())).unwrap();
    assert_eq!(adlar(&U::yeni(t.path())), varsayilan);
    fs::remove_dir(dosya(t.path())).unwrap();

    // Bozuk satırlar atlanır: üç alan, boş ad, ayrılmış adlar, tekrar (ilki kazanır), geçersiz simge.
    let icerik = "B\t🛒\nçok\tfazla\talan\n\t⭐\nTümü\t⭐\n🗑 Çöp\t⭐\nB\t⭐\nVar Olmayan\t🔥\nEv\tiki kelime\nC";
    fs::write(dosya(t.path()), icerik).unwrap();
    let u = U::yeni(t.path());
    assert_eq!(sekmeler(&u).1, [TUMU, "🛒 B", "Ev", "C", "Notlar"].map(String::from));
    // Dosyada olmayan kategori sona eklenir; olmayan kategori görünmez.
    assert!(!u.var("Var Olmayan"));
}

#[test]
fn listede_olmayan_kategoriler_sona_eklenir() {
    let t = tempdir().unwrap();
    drop(kur(t.path()));
    fs::write(t.path().join("kategoriler.txt"), "C\t\nEv\t🛒\n").unwrap();
    let u = U::yeni(t.path());
    assert_eq!(sekmeler(&u).1, [TUMU, "C", "🛒 Ev", "Notlar", "B"].map(String::from));
}
