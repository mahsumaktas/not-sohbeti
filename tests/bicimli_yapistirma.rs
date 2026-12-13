//! Biçimli yapıştırma: panodaki HTML Markdown'a çevrilir, not düz Markdown saklanır, balon biçimli çizilir.

use not_sohbeti::gorunum::{Ekran, Oge, Satir as G};
use not_sohbeti::html::{html_md, yapisal};
use not_sohbeti::parca::{self, Satir};
use not_sohbeti::{M, U};

const HTML: &str = "<meta charset='utf-8'><h2>Rapor &amp; Özet</h2>\
<p>Kısa <strong>paragraf</strong> metni.</p>\
<table><thead><tr><th>Gösterge</th><th>Sonuç</th></tr></thead>\
<tbody><tr><td>Satış</td><td>120</td></tr><tr><td>Maliyet</td><td>80</td></tr></tbody></table>\
<ul><li>bir</li><li>iki<ul><li>alt</li></ul></li></ul>\
<ol><li>ilk</li><li>ikinci</li></ol>\
<blockquote><p>Alıntı metni</p></blockquote>";

const MD: &str = "## Rapor & Özet

Kısa **paragraf** metni.

| Gösterge | Sonuç |
|---|---|
| Satış | 120 |
| Maliyet | 80 |

- bir
- iki
  - alt

1. ilk
2. ikinci

> Alıntı metni";

fn bos_degil<'a>(p: Vec<Satir<'a>>) -> Vec<Satir<'a>> {
    p.into_iter().filter(|s| !matches!(s, Satir::Duz(l) if l.is_empty())).collect()
}

#[test]
fn html_markdowna_cevrilir() {
    assert_eq!(html_md(HTML), MD);
    assert!(yapisal(HTML));
}

#[test]
fn ayrintilar() {
    // Yapışık hücreler ayrı hücre olur; satır sonu, kod bloğu, bağlantı, atılan etiketler, boşluk toplama.
    assert_eq!(html_md("<table><tr><td>Gösterge</td><td>Sonuç</td></tr></table>"), "| Gösterge | Sonuç |\n|---|---|");
    assert_eq!(html_md("<div>a<br>b</div><div>c</div><p>d</p>"), "a\nb\nc\n\nd");
    assert_eq!(html_md("<pre><code>x = 1\n  y = 2\n</code></pre>"), "```\nx = 1\n  y = 2\n```");
    assert_eq!(
        html_md("<p>bak <a href='https://ornek.com/a'>şuraya</a> ve <a href='https://b.com'>https://b.com</a></p>"),
        "bak şuraya (https://ornek.com/a) ve https://b.com"
    );
    assert_eq!(html_md("<style>p{}</style><script>alert(1)</script><p>  çok\n   boşluk  </p>"), "çok boşluk");
    assert_eq!(html_md("<p>a</p>\n\n\n<p>b</p>"), "a\n\nb");
    assert_eq!(html_md("<ol start=3><li>c</li><li>d</li></ol>"), "3. c\n4. d");
    assert_eq!(html_md("<p><strong>kalın </strong>düz</p>"), "**kalın** düz");
    assert_eq!(html_md("<table><tr><td>a|b</td><td>c</td></tr></table>"), "| a\\|b | c |\n|---|---|");
    assert_eq!(html_md("   "), "");
    // Yalnız div ve span taşıyan HTML (editör, terminal) çevrilmez: düz metin kalır.
    assert!(!yapisal("<div><span>  indented</span></div>"));
    assert!(!yapisal("<body><br></body>"));
}

#[test]
fn markdown_satir_turleri() {
    let p = bos_degil(parca::coz(MD));
    assert_eq!(p[0], Satir::Baslik { seviye: 2, metin: "Rapor & Özet" });
    assert_eq!(p[1], Satir::Duz("Kısa **paragraf** metni."));
    let satir = |a: &str, b: &str| vec![a.to_owned(), b.to_owned()];
    assert_eq!(p[2], Satir::Tablo(vec![satir("Gösterge", "Sonuç"), satir("Satış", "120"), satir("Maliyet", "80")]));
    assert_eq!(p[3], Satir::Imli { girinti: 0, metin: "bir" });
    assert_eq!(p[4], Satir::Imli { girinti: 0, metin: "iki" });
    assert_eq!(p[5], Satir::Imli { girinti: 1, metin: "alt" });
    assert_eq!(p[6], Satir::Numarali { girinti: 0, no: 1, metin: "ilk" });
    assert_eq!(p[7], Satir::Numarali { girinti: 0, no: 2, metin: "ikinci" });
    assert_eq!(p[8], Satir::Alinti("Alıntı metni"));
    assert_eq!(p.len(), 9);
    // Madde olmayan, biçimsiz satırlar düz kalır; tek `|` satırı tablo olmaz; etiket başlık olmaz.
    let d = parca::coz("#etiket\n| tek | satır |\n2026. yılında\n- ");
    assert!(d.iter().all(|s| matches!(s, Satir::Duz(_))), "{d:?}");
    let (duz, aralik) = parca::kalin_ayir("a **b** c 2 ** 3 ** 4");
    assert_eq!(duz, "a b c 2 ** 3 ** 4");
    assert_eq!((aralik.len(), aralik[0].start, aralik[0].end), (1, 2, 3));
}

#[test]
fn gizli_ve_isaretlenebilir_madde_degismez() {
    let m = "# Market\n- [x] Süt\n- [ ] Ekmek\n- düz madde\nŞifre: abc123\n| Şifre: x | y |\n| a | b |\n**Şifre:** zzz\n```\n- [ ] kodda\n| a | b |\n```";
    let p = parca::coz(m);
    assert_eq!(p[0], Satir::Baslik { seviye: 1, metin: "Market" });
    assert_eq!(p[1], Satir::Madde { yapildi: true, metin: "Süt", no: 1 });
    assert_eq!(p[2], Satir::Madde { yapildi: false, metin: "Ekmek", no: 2 });
    assert_eq!(p[3], Satir::Imli { girinti: 0, metin: "düz madde" });
    assert!(matches!(p[4], Satir::Gizli { deger: "abc123", no: 4, .. }));
    assert!(matches!(p[5], Satir::Gizli { no: 5, .. }), "tablo satırındaki gizli değer maskeli kalır");
    assert!(matches!(p[6], Satir::Duz("| a | b |")), "gizli satırdan sonra tek satır tablo olmaz");
    assert!(matches!(p[7], Satir::Gizli { no: 7, .. }));
    assert_eq!(p[8], Satir::Kod("- [ ] kodda\n| a | b |".into()));
    assert_eq!(parca::sayac(m), (1, 2));
    assert!(parca::isaretle(m, 2).contains("- [x] Ekmek") && parca::isaretle(m, 3).contains("- düz madde"));
    assert!(!parca::maskele(m, |_| false).contains("abc123"));
}

#[test]
fn balon_bicimli_cizilir() {
    let t = tempfile::tempdir().unwrap_or_else(|e| unreachable!("{e}"));
    let mut u = U::yeni(t.path());
    let e = u.guncelle(M::Pano(Some(format!("{MD}\n\nSon satır **kalın** yazı"))));
    drop(u.arkayi_yurut(e));
    let e = u.guncelle(M::Yaz("?kalın".into()));
    drop(u.arkayi_yurut(e));
    let Ekran::Ana(a) = u.gorunum() else { unreachable!("ana ekran") };
    let balonlar: Vec<_> = a.ogeler.iter().filter_map(|o| if let Oge::Not { balon, .. } = o { Some(balon) } else { None }).collect();
    assert_eq!(balonlar.len(), 1);
    let b = balonlar[0];
    assert!(b.genis && b.sayac.is_none());
    assert!(matches!(&b.govde[0], G::Bolum { seviye: 2, metin } if metin.metin == "Rapor & Özet"));
    assert!(b.govde.iter().any(|s| matches!(s, G::Tablo(t) if t.len() == 3 && t[0][0].metin == "Gösterge" && t[2][1].metin == "80")));
    assert!(b.govde.iter().any(|s| matches!(s, G::Imli { girinti: 1, metin } if metin.metin == "alt")));
    assert!(b.govde.iter().any(|s| matches!(s, G::Numarali { no: 2, metin, .. } if metin.metin == "ikinci")));
    assert!(b.govde.iter().any(|s| matches!(s, G::Alinti(v) if v.metin == "Alıntı metni")));
    // İşaretler çizimde yok; kalın aralığı ve arama vurgusu gösterilen metne göre doğru.
    let son = b.govde.iter().find_map(|s| if let G::Duz(v) = s { Some(v).filter(|v| v.metin.starts_with("Son")) } else { None });
    let son = son.unwrap_or_else(|| unreachable!("son satır"));
    assert_eq!(son.metin, "Son satır kalın yazı");
    assert_eq!((son.kalin.len(), son.kalin[0].start, son.kalin[0].end), (1, 11, 17));
    assert_eq!(son.vurgu.len(), 1);
    assert_eq!(son.vurgu[0].start, 11);
    assert_eq!(son.vurgu[0].end, 17);
    assert_eq!(&son.metin[son.vurgu[0].clone()], "kalın");
    // Kayıt düz Markdown kalır.
    let d = u.defter.as_ref().unwrap_or_else(|e| unreachable!("{e}"));
    assert!(d.notlar.values().any(|n| n.metin.starts_with("## Rapor & Özet") && n.metin.contains("|---|---|")));
}

#[test]
fn yapistirilan_gizli_deger_isaretsiz_kalir() {
    for (html, deger) in [
        ("<p><b>Şifre:</b> abc123</p>", "abc123"),
        ("<p>parola: <code>xyz789</code></p>", "xyz789"),
    ] {
        let md = html_md(html);
        let s = parca::coz(&md);
        assert!(
            s.iter().any(|x| matches!(x, Satir::Gizli { deger: d, .. } if *d == deger)),
            "{md:?} -> {s:?}"
        );
    }
}

#[test]
fn duzen_tablosu_paragraflari_korur() {
    let md = html_md("<table><tr><td><p>Merhaba,</p><p>Toplantı yarın.</p></td></tr></table>");
    assert!(!md.contains('|'), "{md:?}");
    assert!(md.lines().any(|l| l == "Merhaba,") && md.lines().any(|l| l == "Toplantı yarın."), "{md:?}");
}
