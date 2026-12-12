//! Sahte LM Studio sunucusuyla uçtan uca: `python3 sahte.py istek.json &` sonra `cargo test --test zeka -- --ignored`.
use not_sohbeti::zeka::{self, Saglayici};

#[test]
#[ignore = "localhost:1234'te sahte sunucu ister"]
fn yerel_sunucu_model_listesi_ve_akis() {
    let m = zeka::modeller(Saglayici::LmStudio, None).unwrap_or_default();
    assert_eq!(m.iter().map(|x| x.ad.as_str()).collect::<Vec<_>>(), ["gemma-3-1b", "qwen3-4b"]);
    let mut parcalar = Vec::new();
    let kol = zeka::Kol::default();
    let r = zeka::sohbet(Saglayici::LmStudio, "qwen3-4b", "sistem \"tırnak\"\nsatır", "soru ğ", &kol, |p| {
        parcalar.push(p.to_owned());
    });
    let tam = r.unwrap_or_else(|e| unreachable!("{e}"));
    assert!(parcalar.len() >= 3);
    assert_eq!(zeka::dusunmesiz(&tam), "Akşam hazırlık\n- [ ] Süt\n- [ ] İki ekmek ğüşıöç 😀");
}

/// Gerçek yerel modelle bütün yapay zekâ işleri: `ollama serve` açıkken
/// `NOT_ZEKA_MODEL=qwen3:1.7b cargo test --release --test zeka gercek -- --ignored --nocapture`.
#[test]
#[ignore = "çalışan Ollama ve model ister"]
fn gercek_yerel_model() {
    use not_sohbeti::{Ai, Etki, M, U};
    use std::time::Instant;
    let model = std::env::var("NOT_ZEKA_MODEL").unwrap_or_else(|_| "qwen3:1.7b".into());
    let t = tempfile::tempdir().unwrap_or_else(|e| unreachable!("{e}"));
    let ayar = format!("acik=1\nsaglayici=ollama\nmodel={model}\nbulut=openai\noneri=1\n");
    std::fs::write(t.path().join("zeka.txt"), ayar).unwrap_or_default();
    let mut u = U::yeni(t.path());
    // Yazıp gönderir; uygulama modele istek çıkardıysa (sistem, soru) döner.
    let gir = |u: &mut U, s: &str| {
        let _ = u.guncelle(M::Yaz(format!("{}{s}", u.taslak())));
        u.guncelle(M::Gonder).into_iter().find_map(|e| match e {
            Etki::Ai { sistem, soru, .. } => Some((sistem, soru)),
            _ => None,
        })
    };
    let var = |u: &U, s: &str| u.var(s);
    // Uygulamanın çıkardığı isteği gerçek modelle koşturup sonucu uygulamaya verir.
    let kostur = |u: &mut U, ad: &str, istem: Option<(String, String)>| {
        let Some((sistem, soru)) = istem else { return println!("{ad}: iş yok") };
        let bas = Instant::now();
        let r = zeka::sohbet(Saglayici::Ollama, &model, &sistem, &soru, &zeka::Kol::default(), |_| {});
        println!(
            "--- {ad} ({:.1} sn)\n{}",
            bas.elapsed().as_secs_f32(),
            r.as_deref().map_or_else(|e| format!("HATA {e}"), zeka::dusunmesiz)
        );
        let _ = u.guncelle(M::Ai(Ai::Bitti(r)));
    };
    gir(&mut u, "#Ev");
    gir(&mut u, "Elektrik faturası 1.420 TL ödendi, otomatik talimat açık");
    let _ = u.guncelle(M::Kac);
    gir(&mut u, "Apartman aidatı 2.850 TL yöneticiye havale edildi");
    let _ = u.guncelle(M::Kac);
    gir(&mut u, "#İş");
    gir(&mut u, "Müşteri teklifi: teslim 18 Aralık Cuma, bütçe 85.000 TL + KDV, iki taksit");
    let _ = u.guncelle(M::Kac);
    gir(&mut u, "#Notlar");
    let i = gir(&mut u, "Diş hekimi kontrolü için yarın 14:30'a randevu alındı");
    kostur(&mut u, "öneri", i);
    println!("öneri şeridi: {}", var(&u, "Öneri"));
    gir(&mut u, "akşam misafir gelecek süt almayı unutma iki ekmek domates bir de kahve bitmiş fırını 19da aç");
    let _ = u.guncelle(M::Kac); // çalışan öneri isteğini kes
    if var(&u, "Öneri") {
        let _ = u.guncelle(M::Kac); // önceki öneri şeridini kapat; şerit yokken Esc pencereyi şeride indirirdi
    }
    let i = gir(&mut u, ":listele");
    kostur(&mut u, "listele", i);
    assert!(var(&u, "Listeye çevir"));
    let _ = u.guncelle(M::AiUygula(false));
    let son =
        u.defter.as_ref().ok().and_then(|d| d.notlar.values().last().map(|n| n.metin.clone())).unwrap_or_default();
    println!("uygulanan liste:\n{son}");
    assert!(son.contains("- [ ]"));
    gir(&mut u, "musteri gorusmesi bitti yeni modul ocak ortasi cikacak fiyat ayni kaliyor");
    let _ = u.guncelle(M::Kac);
    let i = gir(&mut u, ":duzelt");
    kostur(&mut u, "düzelt", i);
    assert!(var(&u, "Notu güncelle"));
    let _ = u.guncelle(M::Kac);
    gir(&mut u, "#Tümü");
    let i = gir(&mut u, ":sor müşteri teklifinde teslim tarihi ve bütçe neydi?");
    kostur(&mut u, "sor", i);
    println!("kaynak gösterildi: {}", var(&u, "Kaynaklar"));
    let _ = u.guncelle(M::Kac);
    let i = gir(&mut u, "?bu ay ev giderleri");
    kostur(&mut u, "anlamsal arama", i);
    let n = ["0", "1", "2", "3", "4"].into_iter().find(|n| var(&u, &format!("içinde {n} ilgili")));
    // Küçük modelin sözcük seçimi değişkendir: iki ev giderinden en az biri bulunmalı (sabit örnekli sınama
    // tests/denetim.rs `g07_anlamsal_sabit_ornek`).
    println!("anlamsal: 2 ilgili bekleniyor, bulunan {n:?}");
    assert!(n.is_some_and(|n| n != "0"), "anlamsal arama hiçbir ev giderini bulmadı");
}

/// Süreç içi Apple modeli (fm-rs): Apple Intelligence açık ve model inmişse akar, değilse nedenini söyler.
#[test]
#[ignore = "Apple Intelligence ister"]
fn apple_modeli() {
    let durum = zeka::apple_durum();
    // Önkoşul eksikse (Apple Intelligence kapalı, model inmemiş) test geçmiş sayılmaz: nedeni yazılır.
    assert!(durum.is_ok(), "önkoşul eksik: {durum:?}");
    let kol = zeka::Kol::default();
    let mut parcalar = 0;
    let r = zeka::sohbet(Saglayici::Apple, "", "Kısa Türkçe cevap ver.", "İki artı iki kaç?", &kol, |_| {
        parcalar += 1
    });
    println!("{r:?} ({parcalar} parça)");
    assert!(r.is_ok_and(|t| !t.is_empty()) && parcalar > 0);
}
