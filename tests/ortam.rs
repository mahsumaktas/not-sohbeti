//! İncelemedeki ortam bulguları (izinler, dışa aktarma, ayarlar, zaman makinesi). Yalnız geçici veri.
#![allow(clippy::unwrap_used)]
use not_sohbeti::{Arka, Ayar, Defter, Etki, M, Not, U, yurut, zeka::Saglayici};
use std::{fs, os::unix::fs::PermissionsExt};
use tempfile::tempdir;

#[test]
fn a19_gunluk_ve_yedek_izinleri() {
    let t = tempdir().unwrap();
    let k = t.path().join("dizin");
    let mut d = Defter::ac(&k).unwrap();
    d.yaz(vec![(1, Not { kat: "gizli".into(), metin: "KilitliOrnek".into(), ..Not::default() })]).unwrap();
    drop(d);
    let d = Defter::ac(&k).unwrap();
    assert_eq!(yurut(d.otomatik_yedek().unwrap()), M::Disk(Ok(())));
    let M::Dosya(_, Ok(y)) = yurut(d.yedekle(&t.path().join("kopya")).unwrap()) else { unreachable!() };
    let otomatik = fs::read_dir(k.join("yedekler")).unwrap().next().unwrap().unwrap().path();
    let izin = |p: &std::path::Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
    println!("dizin={:o}", izin(&k));
    let mut dis = false;
    for p in [k.join("notlar.txt"), otomatik, y] {
        let icerir = fs::read_to_string(&p).unwrap().contains("KilitliOrnek");
        println!("{} izin={:o} açık_metin={}", p.file_name().unwrap().to_string_lossy(), izin(&p), icerir);
        dis |= icerir && izin(&p) & 0o077 != 0;
    }
    assert!(!dis);
}
#[test]
fn b14_ayni_adli_markdown_korunmali() {
    let t = tempdir().unwrap();
    let mut u = U::yeni(t.path());
    let p = t.path().join("Not Sohbeti.md");
    fs::write(&p, "Kullanıcı belgesi").unwrap();
    u.guncelle(M::Yaz(":disa-aktar".into()));
    u.guncelle(M::Gonder);
    assert_eq!(fs::read_to_string(p).unwrap(), "Kullanıcı belgesi");
}
#[test]
fn b15_bosalt_sonu_yedek() {
    let t = tempdir().unwrap();
    let mut u = U::yeni(t.path());
    u.guncelle(M::MetinEkle("eski_surumu".into()));
    drop(u);
    let mut u = U::yeni(t.path());
    for s in [":sil", ":bosalt"] {
        u.guncelle(M::Yaz(s.into()));
        let e = u.guncelle(M::Gonder);
        u.arkayi_yurut(e);
    }
    assert!(fs::read(t.path().join("notlar.txt")).unwrap().is_empty());
    // Karar gerekir: otomatik yedek (yedekler/<gün>.txt) boşaltılan notu 7 gün taşır; kurtarma yolu da odur.
    // Ürün kararı verilene kadar yedek silinmez, kullanıcıya süresi söylenir.
    assert!(u.var("7 gün"), "{:?}", u.metinler());
}
#[test]
fn a20_kapaliyken_ayarlar_yerel_ag_istememeli() {
    let t = tempdir().unwrap();
    let mut u = U::yeni(t.path());
    u.guncelle(M::Yaz(":ayarlar".into()));
    let e = u.guncelle(M::Gonder);
    let yerel: Vec<_> = e
        .iter()
        .filter_map(|x| match x {
            Etki::Modeller(s, _) if !s.adres().starts_with("macOS") => Some(s.adres()),
            _ => None,
        })
        .collect();
    assert!(yerel.is_empty(), "{yerel:?}");
}
#[test]
fn a21_kategori_gizli_yapildiktan_sonra_gecmis() {
    let t = tempdir().unwrap();
    let mut u = U::yeni(t.path());
    for s in ["KatOrnegi", ":ad gizli", "#Tümü", ":zaman"] {
        u.guncelle(M::Yaz(s.into()));
        u.guncelle(M::Gonder);
    }
    assert!(!u.var("KatOrnegi"));
    u.guncelle(M::Sar(1));
    assert!(!u.var("KatOrnegi"));
}
#[test]
fn g05_hatirlatma_listesi_yakin_olani_gostermeli() {
    let t = tempdir().unwrap();
    let mut d = Defter::ac(t.path()).unwrap();
    let an = jiff::Timestamp::now().as_millisecond();
    d.yaz(
        (1..=201)
            .map(|i| {
                (
                    i,
                    Not {
                        kat: "K".into(),
                        metin: format!("not_{i}_son"),
                        hatirlat: Some(an + 60000 * i),
                        ..Not::default()
                    },
                )
            })
            .collect(),
    )
    .unwrap();
    drop(d);
    let mut u = U::yeni(t.path());
    u.guncelle(M::Yaz("?hatirlatma".into()));
    assert!(u.var("not_1_son"));
}
#[test]
fn g06_saat_sozunu_ayri_yazma() {
    assert!(not_sohbeti::parca::zaman_coz("yarın saat 9", &not_sohbeti::parca::simdi()).is_some());
}
#[test]
fn c04_disk_ve_anahtar_isleri_arkada() {
    let t = tempdir().unwrap();
    let mut u = U::yeni(t.path());
    let arka = |e: &[Etki], f: &dyn Fn(&Arka) -> bool| e.iter().filter(|x| matches!(x, Etki::Arka(a) if f(a))).count();
    // Not kaydı arayüzü bekletmez: diske indirme arka işe kalır.
    u.guncelle(M::Yaz("bir".into()));
    let e = u.guncelle(M::Gonder);
    assert_eq!(arka(&e, &|a| matches!(a, Arka::Esitle(_))), 1);
    // Anahtar Zinciri'ne arkada bakılır; ekran sonuç gelince güncellenir.
    u.guncelle(M::Yaz(":ayarlar".into()));
    let e = u.guncelle(M::Gonder);
    assert_eq!(arka(&e, &|a| matches!(a, Arka::AnahtarBak(_))), 1);
    assert!(u.var("Kaydet") && !u.var("Sil"));
    u.guncelle(M::Ayar(Ayar::AnahtarVar(Saglayici::OpenAi, Ok(true))));
    assert!(u.var("Sil"), "{:?}", u.metinler());
    // Anahtar etkide görünmez, alan hemen boşalır; hata sonucu ekrana çıkar.
    u.guncelle(M::Ayar(Ayar::Anahtar("sk-ornek-9".into())));
    let e = u.guncelle(M::Ayar(Ayar::AnahtarKaydet));
    assert!(!format!("{e:?}").contains("sk-ornek-9") && arka(&e, &|a| matches!(a, Arka::AnahtarKaydet(..))) == 1);
    u.guncelle(M::Ayar(Ayar::AnahtarKaydedildi(Saglayici::OpenAi, Err("Anahtar Zinciri'ne yazılamadı".into()))));
    assert!(u.var("yazılamadı"));
    // Ayar yalnız değişince, atomik yazılır.
    let zeka = |a: &Arka| matches!(a, Arka::Yaz(y, _) if y.ends_with("zeka.txt"));
    let e = u.guncelle(M::Ayar(Ayar::Bulut(Saglayici::Anthropic)));
    assert_eq!(arka(&e, &zeka), 1);
    let e = u.guncelle(M::Ayar(Ayar::Acik(false)));
    assert_eq!(arka(&e, &zeka), 0);
    u.arkayi_yurut(e);
    assert!(fs::read_to_string(t.path().join("zeka.txt")).is_err());
}
#[test]
fn c04_bosalt_arkada_yazilan_kaydi_korur() {
    let t = tempdir().unwrap();
    let mut u = U::yeni(t.path());
    let gir = |u: &mut U, s: &str| {
        u.guncelle(M::Yaz(s.into()));
        u.guncelle(M::Gonder)
    };
    gir(&mut u, "silinecek");
    gir(&mut u, ":sil");
    let is = gir(&mut u, ":bosalt");
    // Boşaltma sürerken yazılan not sıkıştırılmış günlüğe eklenir.
    gir(&mut u, "arada yazilan");
    assert!(!u.var("silinecek") && u.var("arada yazilan"));
    u.arkayi_yurut(is);
    drop(u);
    let d = Defter::ac(t.path()).unwrap();
    let metin: Vec<_> = d.notlar.values().map(|n| n.metin.as_str()).collect();
    assert_eq!(metin, ["arada yazilan"]);
    assert!(!fs::read_to_string(t.path().join("notlar.txt")).unwrap().contains("silinecek"));
}
#[test]
fn e02_buyuk_gunluk_satir_satir_okunur() {
    let t = tempdir().unwrap();
    let mut b = String::new();
    for i in 0..5000 {
        b += &format!("\n{i}\t0\tK\tilk {i}\t\n#1\n{i}\t0\tK\tson {i}\t");
    }
    b += "\n#2\n7\t1\tK\tyarim\t";
    fs::write(t.path().join("notlar.txt"), b).unwrap();
    let d = Defter::ac(t.path()).unwrap();
    assert_eq!(d.notlar.len(), 5000);
    assert_eq!((d.notlar[&7].metin.as_str(), d.notlar[&7].silindi), ("son 7", false));
    assert!(d.uyari.is_some());
    assert_eq!(d.gecmis().unwrap().len(), 10_000);
}
#[test]
fn e02_zaman_satirlari_tek_satir() {
    let t = tempdir().unwrap();
    let mut u = U::yeni(t.path());
    for s in ["Başlık\nikinci satır", ":zaman"] {
        u.guncelle(M::Yaz(s.into()));
        u.guncelle(M::Gonder);
    }
    let not_sohbeti::gorunum::Ekran::Zaman(z) = u.gorunum() else { unreachable!() };
    assert_eq!(z.notlar.iter().map(|n| n.metin.as_str()).collect::<Vec<_>>(), ["Başlık"]);
}
#[test]
fn c08_kacan_uyari_okunana_kadar_durur() {
    let t = tempdir().unwrap();
    let mut u = U::yeni(t.path());
    let mut gir = |s: &str| {
        u.guncelle(M::Yaz(s.into()));
        u.guncelle(M::Gonder)
    };
    gir("ilaç");
    gir(":hatirlat -5 dk");
    // Uygulama kapalıyken geçen hatırlatma uygulamada da durur.
    let e = u.guncelle(M::Zil);
    let govde = e.iter().find_map(|x| if let Etki::Bildir(_, m) = x { Some(m.clone()) } else { None }).unwrap();
    assert!(u.var("kaçırıldı"));
    // Gösterilemeyen bildirim de; başka işlerden sonra da durur, "Tamam"a basınca gider.
    u.guncelle(M::Bildirildi(govde, Err("bildirim izni yok".into())));
    u.guncelle(M::Yaz("başka not".into()));
    u.guncelle(M::Gonder);
    assert!(u.var("bildirim izni yok") && u.var("kaçırıldı"), "{:?}", u.metinler());
    u.guncelle(M::KacanOkundu);
    assert!(!u.var("bildirim izni yok") && !u.var("kaçırıldı"));
}
