use not_sohbeti::gorunum::{Ekran, Oge, Satir};
use not_sohbeti::{Ai, Ayar, Defter, Etki, GIZLI_NOT, M, Not, Tus, U, sade, zeka};
use std::{fs, path::Path};

struct Deneme(U);

impl Deneme {
    fn ac(dizin: &Path) -> Self {
        Self(U::yeni(dizin))
    }
    fn gonder(&mut self, m: M) -> Vec<Etki> {
        let e = self.0.guncelle(m);
        self.0.arkayi_yurut(e)
    }
    /// Ekranda o yazıya basar: sekme, not balonu, "Göster" düğmesi ya da zaman makinesindeki not.
    fn tikla(&mut self, e: &str) -> Vec<Etki> {
        let tam = |s: &str| s == e;
        let iceren = |s: &str| s.contains(e);
        let bul = |eslesme: &dyn Fn(&str) -> bool| -> Option<M> {
            match self.0.gorunum() {
                Ekran::Ana(a) => {
                    if let Some(s) = a.sekmeler.iter().find(|s| eslesme(&s.ad)) {
                        return Some(M::Sekme(s.ad.clone()));
                    }
                    a.ogeler.iter().find_map(|o| {
                        let Oge::Not { balon, .. } = o else { return None };
                        balon.govde.iter().find_map(|s| match s {
                            Satir::Duz(v) | Satir::Baslik(v) | Satir::Madde { metin: v, .. } if eslesme(&v.metin) => {
                                Some(M::Sec(balon.id))
                            }
                            Satir::Gizli { acik, no, .. } if eslesme(if *acik { "Gizle" } else { "Göster" }) => {
                                Some(M::Goster(balon.id, *no))
                            }
                            _ => None,
                        })
                    })
                }
                Ekran::Zaman(z) => z.notlar.iter().find(|n| eslesme(&n.metin)).map(|n| M::Dondur(n.id)),
                _ => None,
            }
        };
        let m = bul(&tam).or_else(|| bul(&iceren)).unwrap_or_else(|| unreachable!("bulunamadı: {e}"));
        self.gonder(m)
    }
    /// Yazma satırının sonuna yazar (yapıştırma gibi).
    fn yaz(&mut self, s: &str) {
        let t = format!("{}{s}", self.0.taslak());
        let _ = self.gonder(M::Yaz(t));
    }
    /// Yazma kutusunda tuşa basar: özel tuşlar çekirdeğe gider, kalanını kutu kendisi işler (Shift+Enter alt satır).
    fn tus(&mut self, t: Tus) {
        match self.0.tus(t) {
            Some(e) => drop(self.0.arkayi_yurut(e)),
            None if t == Tus::ShiftEnter => self.yaz("\n"),
            None => {}
        }
    }
    fn enter(&mut self) {
        self.tus(Tus::Enter);
    }
    /// Satırı yazıp Enter'a basar: not, `#kategori`, `:komut` hepsi aynı yoldan.
    fn gir(&mut self, s: &str) {
        self.yaz(s);
        self.enter();
    }
    fn var(&self, s: &str) -> bool {
        self.0.var(s)
    }
    fn notlar(&self) -> Vec<String> {
        let d = self.0.defter.as_ref().unwrap_or_else(|e| unreachable!("{e}"));
        d.notlar.values().filter(|n| !n.silindi).map(|n| format!("{}: {}", n.kat, n.metin)).collect()
    }
}

fn klasor() -> tempfile::TempDir {
    tempfile::tempdir().unwrap_or_else(|e| unreachable!("{e}"))
}

#[test]
fn yazilir_ve_yeniden_acilinca_durur() {
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    d.gir("ilk");
    d.yaz("sekme\\ters");
    d.tus(Tus::ShiftEnter);
    d.gir("alt satır 😀");
    d.gir("\\#etiket değil, not");
    let beklenen = ["Notlar: ilk", "Notlar: sekme\\ters\nalt satır 😀", "Notlar: #etiket değil, not"];
    assert_eq!(d.notlar(), beklenen);
    assert!(Deneme::ac(t.path()).var("zaten açık"));
    drop(d);
    assert_eq!(Deneme::ac(t.path()).notlar(), beklenen);
}

#[test]
fn komutlar_sil_geri_duzenle_cop() {
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    d.gir("bir");
    d.gir("iki");
    d.gir(":sil"); // seçim yoksa son not
    assert_eq!(d.notlar(), ["Notlar: bir"]);
    d.gir(":geri");
    assert_eq!(d.notlar().len(), 2);
    d.tikla("bir");
    assert!(d.var(":duzenle"));
    d.gir(":d"); // kısaltma yeter
    d.yaz(" bir");
    d.enter();
    assert_eq!(d.notlar(), ["Notlar: bir bir", "Notlar: iki"]);
    d.gir(":duzenle");
    d.tus(Tus::Esc); // vazgeç
    d.gir(":sil");
    d.gir(":cop");
    assert!(d.var("Çöp") && d.var("1 not"));
    d.gir(":getir");
    assert_eq!(d.notlar().len(), 2);
    d.tus(Tus::Esc); // boşken Esc çöpten çıkar
    assert!(d.var("2 not"));
    d.gir(":sil");
    d.gir(":bosalt");
    let dosya = fs::read_to_string(t.path().join("notlar.txt")).unwrap_or_default();
    assert!(!dosya.contains("iki"));
    d.gir(":yok");
    assert!(d.var("Böyle komut yok"));
    drop(d);
    assert_eq!(Deneme::ac(t.path()).notlar(), ["Notlar: bir bir"]);
}

#[test]
fn kategori_tamamla_adlandir_sil() {
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    d.gir("genel");
    d.gir("#🛒 Market");
    d.gir("süt");
    d.gir("#notlar"); // büyük-küçük harf fark etmez
    d.yaz("#mar");
    assert!(d.var("süt") && !d.var("genel")); // "#mar" Market'i önizler
    d.tus(Tus::Tab);
    d.enter();
    d.gir("ekmek");
    assert_eq!(d.notlar()[2], "🛒 Market: ekmek");
    d.gir(":ad Pazar");
    assert_eq!(d.notlar(), ["Notlar: genel", "Pazar: süt", "Pazar: ekmek"]);
    // "#" yazınca kategori listesi açılır; oklarla gezerken notlar önizlenir, Enter geçer.
    d.yaz("#");
    assert!(d.var("ekmek") && d.var("Kategoriler")); // bulunulan kategoride başlar
    d.tus(Tus::Sag); // Tümü
    assert!(d.var("genel") && d.var("ekmek"));
    d.tus(Tus::Sag); // Notlar
    assert!(d.var("genel") && !d.var("ekmek"));
    d.tus(Tus::Sag);
    assert!(d.var("ekmek"));
    d.enter();
    d.tikla("Tümü"); // sekmeye tıklamak da geçirir
    assert!(d.var("genel") && d.var("ekmek"));
    d.tikla("Pazar");
    d.gir(":katsil");
    assert_eq!(d.notlar(), ["Notlar: genel"]);
    d.gir(":geri");
    assert_eq!(d.notlar().len(), 3);
}

#[test]
fn arama_turkce_ve_butun_kategorilerde() {
    for (m, a) in [("İSTANBUL", "istanbul"), ("Iğdır", "ığdır"), ("Çay", "cay"), ("şeker", "SEKER"), ("DIŞ", "dis")]
    {
        assert!(sade(m).contains(&sade(a)), "{m} / {a}");
    }
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    d.gir("#Seyahat");
    d.gir("İstanbul bileti");
    d.gir("#Ev");
    d.gir("musluk");
    d.yaz("?istanbul");
    assert!(!d.var("musluk") && d.var("Arama sonuçları") && d.var("1 not"));
    d.tus(Tus::Esc);
    assert!(d.var("musluk"));
}

#[test]
fn esc_serit_pencereye_indirir() {
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    d.gir("tek not");
    assert!(d.var("1 not"));
    d.tus(Tus::Esc);
    assert!(!d.var("1 not") && d.var("tek not"));
    d.gir("şeritten yazıldı");
    assert!(d.var("şeritten yazıldı"));
    d.tus(Tus::Esc);
    assert!(d.var("2 not"));
}

#[test]
fn bozuk_ve_yarim_satir_digerlerini_bozmaz() {
    let t = klasor();
    let not = |m: &str| Not { kat: "k".into(), metin: m.into(), ..Not::default() };
    let ac = || Defter::ac(t.path()).unwrap_or_else(|e| unreachable!("{e}"));
    let mut d = ac();
    d.yaz(vec![(1, not("bir")), (2, not("a\tb\\n\r\n"))]).unwrap_or_default();
    drop(d);
    let yol = t.path().join("notlar.txt");
    let mut b = fs::read(&yol).unwrap_or_default();
    b.extend(b"\n3\t0\tk\tyar\xff");
    fs::write(&yol, b).unwrap_or_default();
    let mut d = ac();
    d.yaz(vec![(4, not("dört"))]).unwrap_or_default();
    drop(d);
    let d = ac();
    assert_eq!(d.notlar.values().map(|n| n.metin.as_str()).collect::<Vec<_>>(), ["bir", "a\tb\\n\r\n", "dört"]);
    assert_eq!(not_sohbeti::yurut(d.otomatik_yedek().unwrap_or_else(|| unreachable!())), M::Disk(Ok(())));
    assert_eq!(fs::read_dir(t.path().join("yedekler")).map(Iterator::count).unwrap_or(0), 1);
}

#[test]
fn kaydedilemeyen_islem_hata_verir() {
    use std::os::unix::fs::PermissionsExt;
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    d.gir("bir");
    d.gir(":sil");
    let izin = |m| fs::set_permissions(t.path(), fs::Permissions::from_mode(m)).unwrap_or_default();
    izin(0o500);
    d.gir(":bosalt");
    izin(0o700);
    assert!(d.var("Çöp boşaltılamadı"));
    assert_eq!(d.0.defter.as_ref().map(|d| d.notlar.len()).unwrap_or(0), 1);
}

#[test]
fn gorunum() {
    for koyu in [true, false] {
        let t = klasor();
        let mut d = Deneme::ac(t.path());
        let _ = d.gonder(M::Tema(koyu));
        d.gir("Kira dekontunu muhasebeye ilettim 😀");
        d.gir(":sabitle");
        d.gir("Site kapı şifresi: 4829#");
        d.gir(":sabitle");
        d.gir("#🛒 Market");
        d.gir("Akşam market\n- [x] Süt (2 litre)\n- [ ] Salkım domates 1 kg\n- [ ] Filtre kahve");
        d.gir("Ev kira IBAN\nTR42 0006 2000 1234 5678 9012 34");
        d.gir("https://docs.rs/gpui");
        d.gir("Diş hekimi perşembe 14:30, Bağdat Caddesi");
        d.gir(":hatirlat yarın 14:30");
        d.gir("#Fikir");
        d.gir("```\npg_dump notlar > yedek.sql\n```");
        d.gir("#Market");
        d.yaz(":");
        let Ekran::Ana(a) = d.0.gorunum() else { unreachable!("ana ekran bekleniyordu") };
        assert_eq!(d.0.koyu_mu(), koyu);
        assert_eq!(
            a.sekmeler.iter().map(|s| s.ad.as_str()).collect::<Vec<_>>(),
            ["Tümü", "Notlar", "🛒 Market", "Fikir"]
        );
        assert_eq!(a.sekmeler.iter().map(|s| s.sayi).collect::<Vec<_>>(), [None, Some(2), Some(4), Some(1)]);
        assert_eq!(a.sabitler.as_ref().map(|s| s.1.len()), Some(2));
        assert_eq!(a.oneri_kutusu.as_ref().map(|k| (k.kip, k.ogeler.len())), Some((':', 8)));
        assert!(a.oneri_kutusu.as_ref().is_some_and(|k| k.ogeler[0].on));
        // Liste balonu: başlık, işaretli ve işaretsiz maddeler, sayaç; IBAN maskeli; bağlantı ve kod kutusu.
        let balonlar: Vec<_> =
            a.ogeler.iter().filter_map(|o| if let Oge::Not { balon, .. } = o { Some(balon) } else { None }).collect();
        assert_eq!(balonlar.len(), 4);
        assert!(balonlar[0].genis && balonlar[0].sayac.as_deref() == Some("1/3 tamamlandı ·"));
        assert!(matches!(balonlar[0].govde[0], Satir::Baslik(_)));
        assert!(matches!(balonlar[0].govde[1], Satir::Madde { yapildi: true, .. }));
        assert!(
            matches!(&balonlar[1].govde[1], Satir::Gizli { gosterilen, .. } if gosterilen.contains("••••") && !gosterilen.contains("5678"))
        );
        assert!(matches!(balonlar[2].govde[0], Satir::Baglanti(_)));
        assert!(d.var("Yarın 14:30 hatırlatma") && d.var("Bağdat Caddesi"));
        d.tikla("Fikir");
        assert!(
            matches!(d.0.gorunum(), Ekran::Ana(a) if a.ogeler.iter().any(|o| matches!(o, Oge::Not { balon, .. } if matches!(balon.govde[0], Satir::Kod(_)))))
        );
    }
}

#[test]
fn zaman_makinesi_silineni_geri_getirir() {
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    d.gir("bir");
    d.gir("iki");
    d.gir(":sil");
    d.gir(":bosalt"); // "iki" kalıcı silindi, günlükten de gitti
    d.gir("üç");
    d.gir(":duzenle");
    d.gir(", düzeltilmiş");
    d.gir(":zaman");
    assert!(d.var("Zaman makinesi") && d.var("üç, düzeltilmiş"));
    let _ = d.gonder(M::Sar(2)); // "bir" ve ilk "üç" yazıldığı an
    assert!(d.var("sonra değişti") && !d.var("üç, düzeltilmiş"));
    d.tikla("üç");
    d.tus(Tus::Esc);
    assert!(!d.var("Zaman makinesi"));
    assert_eq!(d.notlar(), ["Notlar: bir", "Notlar: üç"]);
    d.gir(":geri"); // zaman yolculuğu da geri alınır
    assert_eq!(d.notlar(), ["Notlar: bir", "Notlar: üç, düzeltilmiş"]);
}

#[test]
fn liste_sabit_hatirlatma_gizli() {
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    d.gir("Market\n- [ ] süt\n- [ ] ekmek");
    assert!(d.var("0/2 tamamlandı"));
    let _ = d.gonder(M::Isaret(d.0.defter.as_ref().map(|d| *d.notlar.keys().next().unwrap_or(&0)).unwrap_or(0), 1));
    assert!(d.var("1/2 tamamlandı"));
    assert!(d.notlar()[0].contains("- [x] süt"));
    d.gir(":sabitle");
    assert!(d.var("SABİTLENENLER (1)"));
    d.gir(":hatirlat yarın 9");
    assert!(d.var("Yarın 09:00 hatırlatma"));
    d.gir(":hatirlat bir ara");
    assert!(d.var("Zaman anlaşılmadı"));
    drop(d);
    // Sabit ve hatırlatma diske yazıldı.
    let mut d = Deneme::ac(t.path());
    assert!(d.var("SABİTLENENLER (1)") && d.var("hatırlatma"));
    d.gir("Şifre: gizli123");
    assert!(!d.var("gizli123") && d.var("Göster"));
    // Göster artık kimlik ister; doğrulanınca açılır.
    let e = d.tikla("Göster");
    let Some(&Etki::Dogrula(id, no)) = e.first() else { unreachable!("kimlik sorusu yok: {e:?}") };
    assert!(!d.var("gizli123"));
    d.gonder(M::Dogrulandi(id, no, false));
    assert!(d.var("Kimlik doğrulanamadı") && !d.var("gizli123"));
    // Yanıtlanmış soruya gelen ikinci yanıt işlenmez; yeniden sorulur.
    d.gonder(M::Dogrulandi(id, no, true));
    assert!(!d.var("gizli123"));
    assert!(matches!(d.tikla("Göster").first(), Some(Etki::Dogrula(..))));
    d.gonder(M::Dogrulandi(id, no, true));
    assert!(d.var("gizli123"));
    d.gir(":listele"); // yapay zekâ kapalıyken açıkça söyler
    assert!(d.var("Yapay zekâ kapalı"));
    d.gir(":disa-aktar");
    let md = fs::read_to_string(t.path().join("Not Sohbeti.md")).unwrap_or_default();
    assert!(md.contains("## Notlar") && md.contains("- [x] süt"));
}

#[test]
fn ayarlar_ekrani_acilir_kapanir() {
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    d.gir(":ayarlar");
    assert!(d.var("Yapay Zekâ Ayarları") && d.var("Yerel Modeller") && d.var("Bulut Sağlayıcılar"));
    assert!(d.var("Yapay zekâ kapalı"));
    let _ = d.gonder(M::Ayar(Ayar::Acik(true)));
    assert!(d.var("Önce bir model seç"));
    let _ = d.gonder(M::Ayar(Ayar::Sec(zeka::Saglayici::Ollama, "qwen3:4b".into())));
    assert!(d.var("Etkin: Yerel · qwen3:4b"));
    let _ = d.gonder(M::Kac);
    assert!(d.var("Yerel · qwen3:4b") && !d.var("Bulut Sağlayıcılar"));
    drop(d);
    let ayar = fs::read_to_string(t.path().join("zeka.txt")).unwrap_or_default();
    assert!(ayar.contains("saglayici=ollama") && ayar.contains("model=qwen3:4b") && ayar.contains("acik=1"));
}

#[test]
fn etkiler_cerceveden_bagimsiz_listedir() {
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    // Açılışta yalnız odak; hatırlatma yoksa zamanlayıcı da yok.
    assert!(matches!(d.0.basla()[..], [Etki::Odak]));
    d.yaz("not");
    // Kutudan gelen metin yankı sayılır: aynı metin tekrar gelince hiçbir şey değişmez.
    assert!(d.gonder(M::Yaz("not".into())).is_empty());
    // Enter: yazma satırı boşalır (Taslak etkisi), hatırlatma yok.
    let e = d.gonder(M::Gonder);
    assert!(matches!(&e[..], [Etki::Taslak(s)] if s.is_empty()));
    // Hatırlatma ekleyince tek zamanlayıcı kurulur; sonra aynı an için yeniden kurulmaz.
    d.yaz(":hatirlat +30 dk");
    let e = d.gonder(M::Gonder);
    assert!(e.iter().any(|x| matches!(x, Etki::Zil(Some(_)))), "{e:?}");
    assert_eq!(e.iter().filter(|x| matches!(x, Etki::Zil(_))).count(), 1);
    assert!(!d.gonder(M::Dondur(0)).iter().any(|x| matches!(x, Etki::Zil(_))));
    // Zaman gelince bildirim, hatırlatma silinir, zamanlayıcı kapanır.
    let e = d.gonder(M::Zil);
    assert!(e.iter().all(|x| !matches!(x, Etki::Bildir(..))), "henüz zamanı gelmedi");
    d.yaz(":sil");
    let e = d.gonder(M::Gonder);
    assert!(e.iter().any(|x| matches!(x, Etki::Zil(None))), "{e:?}");
    // Kopyala, bağlantı aç, şerit, çıkış.
    assert!(matches!(&d.gonder(M::Kopya("x".into()))[..], [Etki::Kopya(s)] if s == "x"));
    assert!(d.var("Kopyalandı"));
    assert!(matches!(&d.gonder(M::Ac("https://a.b".into()))[..], [Etki::Ac(_)]));
    assert!(d.gonder(M::Ac("file:///etc/passwd".into())).is_empty());
    assert!(matches!(&d.gonder(M::Serit)[..], [Etki::Serit(true)]));
    assert!(matches!(&d.gonder(M::Serit)[..], [Etki::Serit(false)]));
    assert!(d.gonder(M::Kapat).iter().any(|x| matches!(x, Etki::Cik)));
}

#[test]
fn ok_tuslari_yalniz_oneri_acikken_alinir() {
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    assert!(d.0.tus(Tus::Asagi).is_none() && d.0.tus(Tus::Yukari).is_none()); // imleç kutuda gezer
    d.yaz(":");
    assert!(d.0.tus(Tus::Sol).is_none() && d.0.tus(Tus::Sag).is_none()); // ":" kipinde yatay oklar kutunun
    assert!(d.0.tus(Tus::Asagi).is_some());
    assert!(matches!(d.0.gorunum(), Ekran::Ana(a) if a.oneri_kutusu.as_ref().is_some_and(|k| k.ogeler[1].on)));
    assert!(d.0.tus(Tus::Yukari).is_some() && d.0.tus(Tus::Yukari).is_some()); // başa sarar: son komut
    // Pencere imleçle kayar: sekizden sonraki seçili komut da görünür.
    assert!(matches!(d.0.gorunum(), Ekran::Ana(a) if a.oneri_kutusu.as_ref().is_some_and(|k| k.bas > 0
        && k.ogeler.last().is_some_and(|x| x.on))));
    assert!(d.0.tus(Tus::ShiftEnter).is_none());
}

#[test]
fn kategori_onerisi_varsayilan_kapali() {
    let t = klasor();
    fs::write(t.path().join("zeka.txt"), "acik=1\nsaglayici=ollama\nmodel=qwen3:4b\n").unwrap_or_default();
    let mut d = Deneme::ac(t.path());
    let yaz = |d: &mut Deneme, s: &str| {
        d.yaz(s);
        d.gonder(M::Gonder).iter().any(|x| matches!(x, Etki::Ai { .. }))
    };
    assert!(!yaz(&mut d, "uzun bir deneme notu yazdım"), "öneri kendiliğinden başlamaz");
    d.gonder(M::Ayar(Ayar::Ac));
    d.gonder(M::Ayar(Ayar::Oneri(true)));
    d.gonder(M::Ayar(Ayar::Kapat));
    assert!(yaz(&mut d, "ikinci uzun deneme notu"), "ayarda açılınca öneri istenir");
    assert!(fs::read_to_string(t.path().join("zeka.txt")).unwrap_or_default().contains("oneri=1"));
}

/// Yapay zekâ akışı: istek `Etki::Ai` olarak çıkar, parçalar ve sonuç ileti olarak döner; Esc işi keser.
#[test]
fn yapay_zeka_etkisi_ve_akis() {
    let t = klasor();
    fs::write(t.path().join("zeka.txt"), "acik=1\nsaglayici=ollama\nmodel=qwen3:4b\nbulut=openai\n")
        .unwrap_or_default();
    let mut d = Deneme::ac(t.path());
    d.gir("Market\nsüt ekmek");
    d.yaz(":listele");
    let e = d.gonder(M::Gonder);
    let Some(Etki::Ai { saglayici, model, soru, .. }) = e.iter().find(|x| matches!(x, Etki::Ai { .. })) else {
        unreachable!("istek çıkmadı: {e:?}")
    };
    assert_eq!((*saglayici, model.as_str()), (zeka::Saglayici::Ollama, "qwen3:4b"));
    assert!(soru.contains("süt ekmek"));
    assert!(d.var("Düşünüyor"));
    let _ = d.gonder(M::Ai(Ai::Parca("Market\n- [ ] sü".into())));
    let _ = d.gonder(M::Ai(Ai::Parca("t\n- [ ] ekmek".into())));
    assert!(d.var("ekmek") && !d.var("Listeye çevir"));
    let _ = d.gonder(M::Ai(Ai::Bitti(Ok("Market\n- [ ] süt\n- [ ] ekmek".into()))));
    assert!(d.var("Listeye çevir") && d.var("Vazgeç") && d.var("Esc kapat"));
    // Boş satırda Enter öneriyi uygular: aynı not işaretlenebilir listeye döner.
    let _ = d.gonder(M::Gonder);
    assert_eq!(d.notlar(), ["Notlar: Market\n- [ ] süt\n- [ ] ekmek"]);
    // Esc çalışan işi keser ve kartı kapatır.
    d.gir(":listele");
    assert!(d.var("Esc iptal"));
    let e = d.gonder(M::Kac);
    assert!(e.iter().any(|x| matches!(x, Etki::Iptal(_))));
    assert!(!d.var("Esc iptal"));
    // Hata sonucu karta yazılır.
    d.gir(":listele");
    let _ = d.gonder(M::Ai(Ai::Bitti(Err("Bağlanılamadı".into()))));
    assert!(d.var("Olmadı: Bağlanılamadı"));
}

/// Model listesi, anahtarlı getirme ve yerel sağlayıcıların ayrı istenmesi.
#[test]
fn ayarlar_arka_plan_istekleri() {
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    d.yaz(":ayarlar");
    let e = d.gonder(M::Gonder);
    let yerel: Vec<_> =
        e.iter().filter_map(|x| if let Etki::Modeller(s, a) = x { Some((*s, *a)) } else { None }).collect();
    // Yapay zekâ kapalıyken yerel sunuculara bağlanılmaz; cihazdaki Apple modeline bakılır.
    assert_eq!(yerel, [(zeka::Saglayici::Apple, false)]);
    assert!(d.var("Bakılıyor…") && d.var("Aranmadı"));
    let model = |a: &str| zeka::Model { ad: a.into(), not: "2 GB".into() };
    let _ = d.gonder(M::Ayar(Ayar::Modeller(zeka::Saglayici::Ollama, Ok(vec![model("qwen3:4b")]))));
    let _ = d.gonder(M::Ayar(Ayar::Modeller(zeka::Saglayici::LmStudio, Err("Bağlanılamadı".into()))));
    assert!(d.var("qwen3:4b") && d.var("Algılanmadı") && d.var("Yenile"));
    let e = d.gonder(M::Ayar(Ayar::Getir(zeka::Saglayici::LmStudio)));
    assert!(matches!(&e[..], [Etki::Modeller(zeka::Saglayici::LmStudio, true)]));
    assert!(sade("Yerel Modeller").contains("yerel"));
}

#[test]
fn pencere_kapaninca_taslak_not_olur_ama_uygulama_calisir() {
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    d.yaz("yarım kalan");
    let e = d.gonder(M::PencereKapandi);
    assert!(e.iter().all(|x| !matches!(x, Etki::Cik)), "çıkış yok, hatırlatmalar ve kısayol sürer");
    assert_eq!(d.notlar(), ["Notlar: yarım kalan"]);
    d.yaz("?arama");
    // Arama sorgusu not olmaz, kapanışta silinir (yeniden açılan pencerede ham sorgu kalmaz).
    assert!(matches!(&d.gonder(M::PencereKapandi)[..], [Etki::Taslak(t)] if t.is_empty()));
    assert_eq!(d.notlar().len(), 1, "arama sorgusu not olmaz");
}

/// Gösterilen notların (sırayla) düz metinleri.
fn gorunenler(d: &Deneme) -> Vec<String> {
    let Ekran::Ana(a) = d.0.gorunum() else { return Vec::new() };
    let metin = |v: &not_sohbeti::gorunum::Vurgulu| v.metin.clone();
    a.ogeler
        .iter()
        .filter_map(|o| if let Oge::Not { balon, .. } = o { Some(balon) } else { None })
        .map(|b| {
            b.govde
                .iter()
                .map(|s| match s {
                    Satir::Baslik(v) | Satir::Duz(v) | Satir::Madde { metin: v, .. } => metin(v),
                    _ => String::new(),
                })
                .collect::<Vec<_>>()
                .join("|")
        })
        .collect()
}

#[test]
fn akilli_listeler() {
    let t = klasor();
    // Çok eski bir not: "bugün" listesine girmemeli.
    fs::write(t.path().join("notlar.txt"), "\n1000\t0\tNotlar\teski not\t").unwrap_or_default();
    let mut d = Deneme::ac(t.path());
    d.gir("Market\n- [x] süt\n- [ ] ekmek\n- [ ] peynir");
    d.gir("düz not");
    d.gir("- [ ] başlıksız iş");
    d.gir("Toplantı\n- [x] bitti");
    d.gir("randevu notu");
    d.gir(":hatirlat +90 dk");
    d.gir("erken not");
    d.gir(":hatirlat +20 dk");
    // ?acik: yalnız işaretlenmemiş maddeler, hangi nottan geldiği başlıkla görünür.
    d.gir("?acik");
    assert_eq!(gorunenler(&d), ["Market|ekmek|peynir", "başlıksız iş"]);
    assert!(d.var("Akıllı liste: ") && d.var("açık maddeler") && !d.var("süt"));
    assert!(d.gonder(M::Gonder).is_empty() && d.var("Akıllı liste: "), "Enter bu listede bir şey yapmaz");
    // ?hatirlatma: zamana göre sıralı, en yakın başta.
    d.0.guncelle(M::Yaz("?hatirlatma".into()));
    assert_eq!(gorunenler(&d), ["erken not", "randevu notu"]);
    // ?bugun: bugün eklenenler; eski not yok.
    d.0.guncelle(M::Yaz("?bugun".into()));
    let g = gorunenler(&d);
    assert!(g.len() >= 6 && !g.iter().any(|x| x == "eski not"), "{g:?}");
    // Sıradan arama bozulmadı.
    d.0.guncelle(M::Yaz("?eski".into()));
    assert_eq!(gorunenler(&d), ["eski not"]);
}

#[test]
fn birakilan_dosyalar_not_olur() {
    let t = klasor();
    let k = klasor();
    let yol = |a: &str, i: &[u8]| {
        let y = k.path().join(a);
        fs::write(&y, i).unwrap_or_default();
        y
    };
    let dosyalar = vec![
        yol("liste.md", "# Alışveriş\n- [ ] süt\n".as_bytes()),
        yol("not.txt", "Düz metin ğüş".as_bytes()),
        yol("boş.txt", b"  \n"),
        yol("ekran.PNG", b"x"),
        yol("program.bin", b"x"),
    ];
    let mut d = Deneme::ac(t.path());
    d.gir("#Belgeler");
    d.gonder(M::Birak(dosyalar));
    let n = d.notlar();
    assert_eq!(n.len(), 3, "{n:?}");
    assert!(n[0].starts_with("Belgeler: # Alışveriş") && n[1] == "Belgeler: Düz metin ğüş");
    assert!(n[2].starts_with("Belgeler: 🖼 ") && n[2].ends_with("ekran.PNG"));
    assert!(d.var("3 not eklendi") && d.var("atlanan: boş.txt"), "{:?}", d.0.metinler());
    // Hiçbiri eklenemezse hata.
    let b = vec![k.path().join("program.bin")];
    d.gonder(M::Birak(b));
    assert!(d.var("Eklenemedi: program.bin"));
    // Hazır metin (bırakılan ya da panodaki metin) not olur.
    d.gonder(M::MetinEkle("  panodan gelen  ".into()));
    assert_eq!(d.notlar().last().map(String::as_str), Some("Belgeler: panodan gelen"));
    d.gonder(M::MetinEkle("   ".into()));
    assert!(d.var("Eklenecek metin yok"));
}

#[test]
fn eski_tekrar_alani_yok_sayilir() {
    // Eski sürümün yazdığı tekrar alanı okunur ama yok sayılır: not kaybolmaz, hatırlatma bir kez çalar ve silinir.
    let t = klasor();
    let gecmis = jiff::Timestamp::now().as_millisecond() - 5_000;
    fs::write(
        t.path().join("notlar.txt"),
        format!("\n1001\t0;{gecmis}\tNotlar\ttek seferlik\t\n1002\t0;{gecmis};gun:9:0\tNotlar\tgünlük\t"),
    )
    .unwrap_or_default();
    let mut d = Deneme::ac(t.path());
    assert_eq!(d.notlar(), ["Notlar: tek seferlik", "Notlar: günlük"]);
    let e = d.gonder(M::Zil);
    assert_eq!(e.iter().filter(|x| matches!(x, Etki::Bildir(..))).count(), 2);
    let h = |d: &Deneme, id| d.0.defter.as_ref().ok().and_then(|x| x.notlar.get(&id).map(|n| n.hatirlat));
    assert_eq!((h(&d, 1001), h(&d, 1002)), (Some(None), Some(None)));
    // `her …` artık tekrar kurmaz.
    d.gir(":hatirlat her gün 9");
    assert!(d.var("Zaman anlaşılmadı"));
}

#[test]
fn satir_ici_etiketler() {
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    d.gir("toplantı #iş #ev/mutfak yarın");
    d.gir("market #ev");
    d.gir("#Kategori"); // başı # ise kategoridir, etiket değil
    d.gir("kod\n```\n#include <x>\n```");
    d.gir("renk #123 ve düz");
    d.gir("link https://a.b/#bolum");
    let n = |d: &mut Deneme, q: &str| {
        d.0.guncelle(M::Yaz(q.into()));
        gorunenler(d).len()
    };
    assert_eq!(n(&mut d, "?#ev"), 2, "ev ve altındaki ev/mutfak");
    assert_eq!(n(&mut d, "?#ev/mutfak"), 1);
    assert_eq!(n(&mut d, "?#IŞ"), 1, "Türkçe işaret ve büyük harf gözetilmez");
    assert_eq!(n(&mut d, "?#mutfak"), 0, "yalnız üstten eşleşir");
    assert_eq!(n(&mut d, "?#include"), 0, "kod bloğundaki # etiket değil");
    assert_eq!(n(&mut d, "?#"), 2, "herhangi bir etiketli");
    assert!(d.var("Etiket: ") && d.var("2 etiketli"), "{:?}", d.0.metinler());
    assert!(d.gonder(M::Gonder).is_empty(), "Enter bu süzgeçte yapay zekâ çağırmaz");
    // Kategori sistemi aynen: # ile başlayan satır kategoriye geçer, notlara etiket kategori açmaz.
    d.0.guncelle(M::Yaz("#Kategori".into()));
    d.gonder(M::Gonder);
    assert!(d.var("#Kategori") || d.0.metinler().iter().any(|m| m.contains("Kategori")));
}

#[test]
fn menu_cubugu_son_uc_hatirlatma() {
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    let menu = |e: &[Etki]| e.iter().find_map(|x| if let Etki::Menu(m) = x { Some(m.clone()) } else { None });
    // Hatırlatma yokken değişiklik yok, menüye etki gitmez.
    assert!(menu(&d.gonder(M::Yaz("a".into()))).is_none());
    for (metin, an) in [("dördüncü", "+400 dk"), ("ilk", "+10 dk"), ("üçüncü", "+300 dk"), ("ikinci", "+100 dk")]
    {
        d.gir(metin);
        d.yaz(&format!(":hatirlat {an}"));
        let e = d.gonder(M::Gonder);
        assert!(menu(&e).is_some(), "{metin}: menü satırları değişti");
    }
    let e = d.gonder(M::Yaz("x".into()));
    assert!(menu(&e).is_none(), "değişmeyen menü yeniden gönderilmez");
    d.gonder(M::Yaz(String::new()));
    let m = d.0.menu_etkisi();
    let Some(satirlar) = menu(&m) else { unreachable!("menü etkisi yok") };
    assert_eq!(satirlar.len(), 3);
    assert!(
        satirlar[0].ends_with("· ilk") && satirlar[1].ends_with("· ikinci") && satirlar[2].ends_with("· üçüncü"),
        "{satirlar:?}"
    );
}

#[test]
fn pano_komutu_metni_not_yapar() {
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    d.yaz(":pano");
    let e = d.gonder(M::Gonder);
    assert!(e.iter().any(|x| matches!(x, Etki::PanoOku)), "{e:?}");
    d.gonder(M::Pano(None));
    assert!(d.var("Panoda metin yok") && d.notlar().is_empty());
    d.gonder(M::Pano(Some("panodaki satır\nikinci".into())));
    assert_eq!(d.notlar(), ["Notlar: panodaki satır\nikinci"]);
    assert!(d.var("Not eklendi"));
}

#[test]
fn yedekle_atomik() {
    let t = klasor();
    let k = klasor();
    let mut d = Deneme::ac(t.path());
    d.gir("bir");
    d.gir("iki");
    // Yedek: atomik kopya, geçici dosya kalmaz, içerik günlükle aynı.
    let yedek = k.path().join("yedek");
    d.gir(&format!(":yedekle {}", yedek.display()));
    assert!(d.var("Yedeklendi: "), "{:?}", d.0.metinler());
    let dosyalar: Vec<_> = fs::read_dir(&yedek)
        .map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    assert_eq!(dosyalar.len(), 1, "{dosyalar:?}");
    assert!(dosyalar[0].starts_with("not-sohbeti-") && dosyalar[0].ends_with(".txt"));
    let kopya = fs::read(yedek.join(&dosyalar[0])).unwrap_or_default();
    assert_eq!(kopya, fs::read(t.path().join("notlar.txt")).unwrap_or_default());
    // Yedekten açılabilir.
    let b = klasor();
    fs::copy(yedek.join(&dosyalar[0]), b.path().join("notlar.txt")).unwrap_or_default();
    assert_eq!(Deneme::ac(b.path()).notlar().len(), 2);
    d.gir(":yedekle");
    assert!(d.var("Klasörü yaz"));
}

#[test]
fn gizli_kategori_touch_id_ister() {
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    d.gir("#gizli");
    d.gir("hesap sırrı: tamamen gizli içerik\n- [ ] ilk\n- [ ] ikinci");
    d.gir(":hatirlat +5 dk");
    let id = d.0.defter.as_ref().ok().and_then(|x| x.notlar.keys().next().copied()).unwrap_or_default();
    // Kilitli: içerik, madde sayısı, arama, akıllı liste, menü, şerit, zaman makinesi ve dışa aktarma gizli tutar.
    assert!(d.var("Gizli not") && d.var("Göster") && !d.var("tamamen") && !d.var("tamamlandı"));
    d.0.guncelle(M::Yaz("?tamamen".into()));
    assert!(gorunenler(&d).is_empty(), "arama gizli notu bulmaz");
    d.0.guncelle(M::Yaz("?acik".into()));
    assert!(gorunenler(&d).is_empty(), "akıllı liste gizli notu göstermez");
    d.0.guncelle(M::Yaz(String::new()));
    let menu = d.0.menu_etkisi();
    assert!(
        matches!(&menu[..], [Etki::Menu(m)] if m.len() == 1 && m[0].contains("Gizli not") && !m[0].contains("tamamen"))
    );
    d.gir(":kopyala");
    assert!(d.var("Önce Göster") || d.var("önce Göster"), "{:?}", d.0.metinler());
    d.gir(":disa-aktar");
    let md = fs::read_to_string(t.path().join("Not Sohbeti.md")).unwrap_or_default();
    assert!(!md.contains("tamamen"));
    // Göster kimlik ister, doğrulanınca açılır, Gizle istemez.
    let e = d.gonder(M::Goster(id, GIZLI_NOT));
    assert!(matches!(&e[..], [Etki::Dogrula(i, GIZLI_NOT)] if *i == id), "{e:?}");
    d.gonder(M::Dogrulandi(id, GIZLI_NOT, true));
    assert!(d.var("tamamen gizli içerik") && d.var("Gizle") && d.var("0/2 tamamlandı"));
    let e = d.gonder(M::Kopya("x".into()));
    assert!(matches!(&e[..], [Etki::Kopya(_)]));
    // Gizlenince yine kilitli; pencere kapanınca açılanlar kilitlenir.
    assert!(d.gonder(M::Goster(id, GIZLI_NOT)).is_empty() && !d.var("tamamen"));
    d.gonder(M::Dogrulandi(id, GIZLI_NOT, true));
    d.gonder(M::PencereKapandi);
    assert!(!d.var("tamamen"));
    // Bildirim içeriği sızdırmaz.
    let g = jiff::Timestamp::now().as_millisecond() - 5_000;
    drop(d);
    let ic = fs::read_to_string(t.path().join("notlar.txt")).unwrap_or_default();
    fs::write(t.path().join("notlar.txt"), format!("{ic}\n2001\t0;{g}\tgizli\tparola özeti\t")).unwrap_or_default();
    let mut d = Deneme::ac(t.path());
    let e = d.gonder(M::Zil);
    assert!(e.iter().any(|x| matches!(x, Etki::Bildir(_, m) if m == "🔒 Gizli not")), "{e:?}");
    assert!(!d.var("parola özeti"));
}

/// Satır içi şifre de kimlik ister: kopyala, düzenle ve yedek; zaman makinesi maskeli gösterir.
#[test]
fn satir_ici_gizli_kimliksiz_cikmaz() {
    let t = klasor();
    let mut d = Deneme::ac(t.path());
    d.gir("Wifi şifre: gizli123");
    d.gir(":kopyala");
    assert!(d.var("önce Göster ile Touch ID"), "kopya kimliksiz geçti");
    d.gir(":duzenle");
    assert!(!d.0.taslak().contains("gizli123"));
    let y = t.path().join("yedek");
    d.yaz(&format!(":yedekle {}", y.display()));
    d.tus(Tus::Enter);
    assert!(!y.exists() || fs::read_dir(&y).map(|r| r.count()).unwrap_or(0) == 0, "yedek kimliksiz yazıldı");
    d.gonder(M::Dogrulandi(0, usize::MAX, true));
    assert_eq!(fs::read_dir(&y).map(|r| r.count()).unwrap_or(0), 1, "onaydan sonra yedek yok");
    d.gir(":zaman");
    assert!(!d.var("gizli123"));
}
