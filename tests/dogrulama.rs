//! İkinci doğrulama turunun (12 Ara 2026) seçilen bulguları: her test bir bulgunun beklenen davranışını sınar.
//! Yalnız geçici dizin ve yapay notlar; gerçek pano, doğrulama, bildirim ya da bulut çağrısı yok.
#![allow(clippy::unwrap_used)]
use not_sohbeti::{Ai, Defter, Etki, GIZLI_NOT, M, Not, TASLAK, Tus, U, parca, yurut};
use std::fs;
use tempfile::{TempDir, tempdir};

const IZ: &str = "Denek742";

fn ac(model: &str) -> (TempDir, U) {
    let t = tempdir().unwrap();
    if !model.is_empty() {
        fs::write(t.path().join("zeka.txt"), format!("acik=1\nsaglayici={model}\nmodel=ornek\noneri=1\n")).unwrap();
    }
    let mut u = U::yeni(t.path());
    u.disa = t.path().into();
    (t, u)
}
fn gir(u: &mut U, s: &str) -> Vec<Etki> {
    u.guncelle(M::Yaz(s.into()));
    let e = u.guncelle(M::Gonder);
    u.arkayi_yurut(e)
}
fn db(u: &U) -> &Defter {
    u.defter.as_ref().unwrap()
}
fn id(u: &U) -> i64 {
    *db(u).notlar.keys().next_back().unwrap()
}
fn son(u: &U) -> &Not {
    &db(u).notlar[&id(u)]
}
fn sor(e: &[Etki]) -> Option<&str> {
    e.iter().find_map(|x| match x {
        Etki::Ai { soru, .. } => Some(soru.as_str()),
        _ => None,
    })
}
fn cevap(u: &mut U, s: &str) {
    u.guncelle(M::Ai(Ai::Bitti(Ok(s.into()))));
}
fn izin(u: &mut U, i: i64, no: usize) {
    assert!(u.guncelle(M::Goster(i, no)).iter().any(|e| matches!(e, Etki::Dogrula(..))));
    u.guncelle(M::Dogrulandi(i, no, true));
}
fn not(s: &str) -> Not {
    Not { kat: "K".into(), metin: s.into(), ..Not::default() }
}
fn koy(b: impl AsRef<[u8]>) -> TempDir {
    let t = tempdir().unwrap();
    fs::write(t.path().join("notlar.txt"), b).unwrap();
    t
}

#[test]
fn k01_yarim_islem_sonraki_kaydi_yutmaz() {
    // Yarım `#3` işlemini izleyen işlem kapatıp açınca da durur: her kesim noktasında.
    let t = tempdir().unwrap();
    let p = t.path().join("notlar.txt");
    let mut d = Defter::ac(t.path()).unwrap();
    d.yaz((1..=3).map(|i| (i, not("önce"))).collect()).unwrap();
    let bas = fs::read(&p).unwrap().len();
    d.yaz((1..=3).map(|i| (i, not("sonra"))).collect()).unwrap();
    drop(d);
    let b = fs::read(&p).unwrap();
    for j in bas..b.len() {
        fs::write(&p, &b[..j]).unwrap();
        let mut d = Defter::ac(t.path()).unwrap();
        assert!(d.notlar.values().all(|n| n.metin == "önce"), "kesim {j}");
        d.yaz(vec![(4, not("kalmalı")), (5, not("ikinci"))]).unwrap();
        drop(d);
        let d = Defter::ac(t.path()).unwrap();
        assert_eq!(d.notlar.len(), 5, "kesim {j}: yeni işlem kayboldu");
    }
    // Başlıksız eski biçim aynen okunur.
    let d = Defter::ac(koy("1\t0\tK\teski\t\n2\t2;5\tK\tiki\t\n1\t1\tK\teski\t").path()).unwrap();
    assert!(d.uyari.is_none() && d.notlar[&1].silindi && d.notlar[&2].sabit);
}

#[test]
fn k02_bozuk_baslik_kismi_uygulanmaz() {
    for h in ["#2\r", "#x", "#0", "#"] {
        let t = koy(format!("1\t0\tK\tönce\t\r\n{h}\n1\t1\tK\tönce\t\r\n2\t0\tK\teksik\n#1\n3\t0\tK\tsonra\t"));
        let d = Defter::ac(t.path()).unwrap();
        assert!(!d.notlar[&1].silindi && d.uyari.is_some(), "{h:?}: bozuk işlemin silmesi uygulandı");
        assert!(d.notlar.contains_key(&3) && !d.notlar.contains_key(&2), "{h:?}");
    }
}

#[test]
fn k05_bozuk_gunluk_saglam_yedegi_ezmez() {
    let t = koy("#1\n1\t0\tK\tsağlam\t");
    let d = Defter::ac(t.path()).unwrap();
    yurut(d.otomatik_yedek().unwrap());
    drop(d);
    let gun = fs::read_dir(t.path().join("yedekler")).unwrap().next().unwrap().unwrap().path();
    fs::write(t.path().join("notlar.txt"), "#1\n1\t0\tK\tyarım").unwrap();
    let d = Defter::ac(t.path()).unwrap();
    assert!(d.uyari.is_some());
    yurut(d.otomatik_yedek().unwrap());
    assert!(fs::read_to_string(&gun).unwrap().contains("sağlam"), "sağlam yedek ezildi");
    let bozuk = gun.with_file_name(gun.file_stem().unwrap().to_string_lossy().into_owned() + "-bozuk.txt");
    assert!(fs::read_to_string(bozuk).unwrap().contains("yarım"), "bozuk günlük ayrı kopyada");
}

#[test]
fn k06_disa_aktarma_komsu_belgeyi_silmez() {
    let (t, mut u) = ac("");
    let y = t.path().join("Not Sohbeti.yeni");
    fs::write(&y, "kullanıcı belgesi").unwrap();
    gir(&mut u, "içerik");
    gir(&mut u, ":disa-aktar");
    assert!(fs::read_to_string(t.path().join("Not Sohbeti.md")).unwrap().contains("içerik"));
    assert_eq!(fs::read_to_string(y).unwrap(), "kullanıcı belgesi");
    assert!(
        !fs::read_dir(t.path())
            .unwrap()
            .flatten()
            .any(|f| f.file_name().to_string_lossy().ends_with(".yeni") && f.file_name() != "Not Sohbeti.yeni")
    );
}

#[test]
fn o01_gorunmeyen_kart_onaylanmaz() {
    for kip in [":serit", ":zaman"] {
        for cmd in [":listele", ":duzelt"] {
            let (_t, mut u) = ac("openai");
            gir(&mut u, "asıl");
            assert!(sor(&gir(&mut u, cmd)).is_some());
            gir(&mut u, kip);
            cevap(&mut u, "değişmiş\n- yeni");
            u.tus(Tus::Enter);
            assert_eq!(son(&u).metin, "asıl", "{kip} {cmd}: görünmeyen kart Enter ile uygulandı");
        }
    }
    let (_t, mut u) = ac("ollama");
    gir(&mut u, "uzun deneme notu");
    gir(&mut u, ":serit");
    cevap(&mut u, r#"{"kategori":"Ev"}"#);
    u.tus(Tus::Tab);
    assert_eq!(son(&u).kat, "Notlar", "şeritte Tab görünmeyen öneriyi uyguladı");
}

#[test]
fn o02_gizlenen_ya_da_silinen_kaynagin_karti_duser() {
    let (_t, mut u) = ac("openai");
    gir(&mut u, IZ);
    gir(&mut u, ":duzelt");
    gir(&mut u, ":ad gizli");
    assert!(son(&u).gizli_mi());
    cevap(&mut u, &format!("{IZ} sonuç"));
    assert!(!u.var(IZ) && !u.var("Notu güncelle") && !u.var("Yeni not ekle"));

    let (t, mut u) = ac("openai");
    gir(&mut u, "asıl");
    gir(&mut u, ":duzelt");
    gir(&mut u, ":sil");
    gir(&mut u, ":bosalt");
    cevap(&mut u, "asıl düzeltilmiş");
    assert!(!u.var("asıl düzeltilmiş"));
    u.guncelle(M::AiUygula(true));
    drop(u);
    assert!(Defter::ac(t.path()).unwrap().notlar.is_empty(), "kalıcı silinen not karttan geri geldi");
}

#[test]
fn o03_eski_kart_degisen_hedefe_uygulanmaz() {
    let (_t, mut u) = ac("openai");
    gir(&mut u, "asıl");
    gir(&mut u, ":duzelt");
    gir(&mut u, ":sil");
    cevap(&mut u, "değişmiş");
    assert!(!u.var("Notu güncelle"));
    u.tus(Tus::Enter);
    assert_eq!(son(&u).metin, "asıl", "çöpteki not değişti");
    // Öneri istendikten sonra not değişirse öneri düşer: yanıt önce de sonra da gelse.
    for once in [true, false] {
        let (_t, mut u) = ac("ollama");
        gir(&mut u, "uzun deneme notu");
        let yanit = r#"{"kategori":"Ev","hatirlat":"2035-10-05 09:20"}"#;
        if once {
            cevap(&mut u, yanit);
        }
        gir(&mut u, ":duzenle");
        gir(&mut u, "başka içerik");
        gir(&mut u, ":hatirlat yarın 9");
        if !once {
            cevap(&mut u, yanit);
        }
        let n = son(&u).clone();
        u.tus(Tus::Tab);
        assert_eq!(son(&u), &n, "eski öneri yeni hâli ezdi (yanıt önce: {once})");
    }
}

#[test]
fn o04_arama_secimi_silinir() {
    let (_t, mut u) = ac("");
    gir(&mut u, "seçilen");
    let i = id(&u);
    gir(&mut u, "#B");
    gir(&mut u, "alakasız");
    let j = id(&u);
    u.guncelle(M::Yaz("?seçilen".into()));
    u.guncelle(M::Sec(i));
    gir(&mut u, ":sil");
    assert!(db(&u).notlar[&i].silindi && !db(&u).notlar[&j].silindi, "seçilen yerine başka not silindi");
}

#[test]
fn o05_sekme_degisince_duzenleme_kaydedilir() {
    let (_t, mut u) = ac("");
    gir(&mut u, "eski");
    let i = id(&u);
    gir(&mut u, "#B");
    gir(&mut u, "#Notlar");
    gir(&mut u, ":duzenle");
    u.guncelle(M::Yaz("eski düzeltilmiş".into()));
    u.guncelle(M::Sekme("B".into()));
    assert_eq!(db(&u).notlar[&i].metin, "eski düzeltilmiş", "düzenleme geçişte kaydedilir");
    gir(&mut u, "değişim");
    assert_eq!(db(&u).notlar[&i].metin, "eski düzeltilmiş", "görünmeyen not değişti");
    assert_eq!((son(&u).metin.as_str(), son(&u).kat.as_str()), ("değişim", "B"));
}

#[test]
fn o06_kapanis_gizli_taslagi_gizli_yazar_model_calismaz() {
    let (_t, mut u) = ac("ollama");
    gir(&mut u, "açık");
    gir(&mut u, "#gizli");
    u.guncelle(M::Yaz(format!("özel içerik {IZ}")));
    u.guncelle(M::Sekme("Notlar".into()));
    let e = u.guncelle(M::PencereKapandi);
    assert_eq!((son(&u).gizli_mi(), u.var(IZ), sor(&e).is_some()), (true, false, false));
    // Sıradan taslağın kapanış kaydı da öneri istemez.
    u.guncelle(M::Yaz("önemli bir deneme metni".into()));
    assert!(sor(&u.guncelle(M::PencereKapandi)).is_none());
    assert_eq!(son(&u).metin, "önemli bir deneme metni");
}

/// Kaydedilemeyen gizli düzenleme: 1 KiB yazma sınırlı alt süreçte çalışır (EFBIG), gerçek disk doldurulmaz.
fn yazma_hatasi() {
    let (_t, mut u) = ac("");
    gir(&mut u, "#gizli");
    gir(&mut u, IZ);
    let i = id(&u);
    izin(&mut u, i, GIZLI_NOT);
    gir(&mut u, ":duzenle");
    u.guncelle(M::Yaz(format!("{IZ} {}", "x".repeat(4096))));
    u.guncelle(M::PencereKapandi);
    assert!(u.var("Kaydedilemedi") && !u.taslak().contains(IZ), "kilitli notun taslağı girişte kaldı");
    let cik = |e: Vec<Etki>| e.iter().any(|x| matches!(x, Etki::Cik));
    assert!(!cik(u.guncelle(M::Kapat)) && cik(u.guncelle(M::Kapat)));
    // Taslak kaybolmaz: boş satırda Enter kimlik sorar, doğrulanınca geri gelir.
    assert!(u.guncelle(M::Gonder).iter().any(|e| matches!(e, Etki::Dogrula(0, TASLAK))));
    u.guncelle(M::Dogrulandi(0, TASLAK, true));
    assert!(u.taslak().starts_with(IZ));
}

#[test]
fn o07_kapanista_sorgu_ve_kaydedilemeyen_gizli_taslak_kalmaz() {
    if std::env::var_os("SINIRLI_ALT_SUREC").is_some() {
        return yazma_hatasi();
    }
    let (_t, mut u) = ac("openai");
    gir(&mut u, &format!("?pin: {IZ}"));
    u.guncelle(M::PencereKapandi);
    assert_eq!((u.taslak().contains(IZ), u.var(IZ)), (false, false));
    let sinirli = r#"
import os,resource,signal,sys
signal.signal(signal.SIGXFSZ,signal.SIG_IGN)
resource.setrlimit(resource.RLIMIT_FSIZE,(1024,1024))
os.execv(sys.argv[1],[sys.argv[1],"--exact","o07_kapanista_sorgu_ve_kaydedilemeyen_gizli_taslak_kalmaz"])
"#;
    let out = std::process::Command::new("/usr/bin/python3")
        .args(["-I", "-c", sinirli])
        .arg(std::env::current_exe().unwrap())
        .env("SINIRLI_ALT_SUREC", "1")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
}

#[test]
fn o12_degisikliksiz_duzenleme_bosluklari_korur() {
    let (_t, mut u) = ac("");
    let s = "    girinti\nson\t \n";
    let i = db(&u).yeni_kimlik();
    u.defter.as_mut().unwrap().yaz(vec![(i, Not { kat: "Notlar".into(), metin: s.into(), ..Not::default() })]).unwrap();
    gir(&mut u, ":duzenle");
    assert_eq!(u.taslak(), s);
    u.guncelle(M::PencereKapandi);
    assert_eq!(son(&u).metin, s);
}

#[test]
fn p08_gizle_duzenlemeyi_ve_satir_izinlerini_kilitler() {
    let (_t, mut u) = ac("");
    gir(&mut u, "#gizli");
    gir(&mut u, &format!("gövde\npin: {IZ}"));
    let i = id(&u);
    izin(&mut u, i, GIZLI_NOT);
    izin(&mut u, i, 1);
    assert!(u.var(IZ));
    u.guncelle(M::Goster(i, GIZLI_NOT));
    izin(&mut u, i, GIZLI_NOT);
    assert!(u.var("gövde") && !u.var(IZ), "satır izni ana kilitten sonra da açık");
    izin(&mut u, i, 1);
    gir(&mut u, ":duzenle");
    assert!(u.taslak().contains(IZ));
    u.guncelle(M::Goster(i, GIZLI_NOT));
    assert!(!u.taslak().contains(IZ) && !u.var(IZ), "kilitli notun düzenleme alanı açık");
}

#[test]
fn p10_copte_soru_canli_notlara_gitmez() {
    let (_t, mut u) = ac("openai");
    gir(&mut u, "plan bir");
    gir(&mut u, "#B");
    gir(&mut u, "plan iki");
    gir(&mut u, "plan üç");
    gir(&mut u, ":sil");
    gir(&mut u, ":cop");
    assert_eq!(db(&u).notlar.values().filter(|n| n.silindi).count(), 1);
    assert!(sor(&gir(&mut u, ":sor plan")).is_none() && u.var("Çöpte :sor çalışmaz"));
}

#[test]
fn m01_yarim_ya_da_bozuk_akis_basari_sayilmaz() {
    use std::io::{BufRead, BufReader, Read, Write};
    // LM Studio'nun adresinde sahte sunucu; yer doluysa (LM Studio açık) test atlanır.
    let Ok(dinle) = std::net::TcpListener::bind("127.0.0.1:1234") else {
        return eprintln!("127.0.0.1:1234 dolu: atlandı");
    };
    let veri = |m: &str| format!("data: {}\n\n", serde_json::json!({"choices":[{"delta":{"content":m}}]}));
    let (ilk, son) = (veri("ilk"), "data: [DONE]\n\n");
    for (ad, govde, beklenen) in [
        ("normal", format!("{ilk}{}{son}", veri(" 😀")), Some("ilk 😀")),
        ("son yok", ilk.clone(), None),
        ("bozuk JSON", format!("{ilk}data: {{hata\n\n{son}"), None),
        ("hata olayı", format!("{ilk}data: {{\"error\":{{\"message\":\"dur\"}}}}\n\n{son}"), None),
        ("sondan sonra", format!("{ilk}{son}{}", veri("sonrası")), Some("ilk")),
        ("sınır", format!("{ilk}data: {{\"choices\":[{{\"finish_reason\":\"length\"}}]}}\n\n{son}"), None),
        ("metinsiz", "data: bozuk\n\n".into(), None),
    ] {
        let sunucu = std::thread::scope(|k| {
            k.spawn(|| {
                let (s, _) = dinle.accept().unwrap();
                let mut r = BufReader::new(&s);
                let mut uzun = 0;
                loop {
                    let mut l = String::new();
                    r.read_line(&mut l).unwrap();
                    if l.trim().is_empty() {
                        break;
                    }
                    if let Some(x) = l.strip_prefix("Content-Length: ") {
                        uzun = x.trim().parse().unwrap();
                    }
                }
                r.read_exact(&mut vec![0; uzun]).unwrap();
                let b = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{govde}",
                    govde.len()
                );
                (&s).write_all(b.as_bytes()).unwrap();
            });
            not_sohbeti::zeka::sohbet(
                not_sohbeti::zeka::Saglayici::LmStudio,
                "test",
                "sistem",
                "soru",
                &Default::default(),
                |_| {},
            )
        });
        assert_eq!(sunucu.as_deref().ok(), beklenen, "{ad}: {sunucu:?}");
    }
}

#[test]
fn p01_markdown_bicimli_etiket_maskelenir() {
    for l in
        [format!("**Şifre:** {IZ}"), format!("__pin:__ {IZ}"), format!("*Parola*: {IZ}"), format!("- **PIN**: {IZ}")]
    {
        assert!(!parca::maskele(&l, |_| false).contains(IZ), "{l}");
    }
    let (_t, mut u) = ac("");
    gir(&mut u, &format!("banka\n**Şifre:** {IZ}"));
    assert!(u.var("banka") && !u.var(IZ));
}
