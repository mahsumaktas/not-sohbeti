//! Panodaki HTML'i düz Markdown'a çevirir (saf, ekransız). Not metni düz Markdown saklanır; biçim yalnız çizimde yorumlanır.
//! Kapsam: başlık, paragraf, madde ve numaralı liste (iç içe), alıntı, tablo, kalın, kod, bağlantı; öteki etiketler
//! yalnız metin olarak geçer, `script` ve `style` atılır.

use html5ever::{ParseOpts, parse_document, tendril::TendrilSink};
use markup5ever_rcdom::{Handle, NodeData, RcDom};

/// Çevirmeye değer biçim var mı: tablo, başlık, liste, alıntı, kalın, kod bloğu, bağlantı. Yalnız `div` ve `span`
/// taşıyan HTML (kod düzenleyici, terminal) düz metinden iyi değildir: girinti kaybolur, o zaman düz metin kalır.
pub fn yapisal(html: &str) -> bool {
    const ETIKET: [&str; 17] = [
        "table", "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "li", "blockquote", "strong", "b", "pre", "a", "dl",
        "code",
    ];
    let k = html.to_lowercase();
    ETIKET.iter().any(|e| {
        k.match_indices(&format!("<{e}")).any(|(i, m)| {
            k[i + m.len()..].chars().next().is_some_and(|c| c == '>' || c == '/' || c.is_whitespace())
        })
    })
}

/// HTML'i Markdown'a çevirir; boş ya da yalnız boşluk içeren HTML'de boş metin döner.
pub fn html_md(html: &str) -> String {
    let dom = parse_document(RcDom::default(), ParseOpts::default()).one(html);
    let mut c = Cikti::default();
    cocuklar(&dom.document, Bag::default(), &mut c);
    c.bitir().join("\n")
}

/// Çıktı satırları; ardışık boş satırlar ve baştaki boş satır `bos` ile oluşmaz.
#[derive(Default)]
struct Cikti {
    satirlar: Vec<String>,
    /// Liste maddesinin içi: paragraflar arası boş satır yok.
    siki: bool,
}

impl Cikti {
    fn ekle(&mut self, s: String) {
        self.satirlar.push(s);
    }

    /// Blokları ayıran tek boş satır.
    fn bos(&mut self) {
        if !self.siki && self.satirlar.last().is_some_and(|l| !l.is_empty()) {
            self.satirlar.push(String::new());
        }
    }

    /// Satır sonu boşlukları ve baştaki, sondaki, art arda boş satırlar atılır.
    fn bitir(self) -> Vec<String> {
        let mut o: Vec<String> = Vec::new();
        for l in self.satirlar {
            let l = l.trim_end().to_owned();
            if l.is_empty() && o.last().is_none_or(String::is_empty) {
                continue;
            }
            o.push(l);
        }
        while o.last().is_some_and(String::is_empty) {
            o.pop();
        }
        o
    }
}

#[derive(Clone, Copy, Default)]
struct Bag {
    /// Başlık ve tablo başlığı zaten kalındır: `**` eklenmez.
    kalin_yok: bool,
}

fn ad(n: &Handle) -> Option<String> {
    match &n.data {
        NodeData::Element { name, .. } => Some(name.local.as_ref().to_ascii_lowercase()),
        _ => None,
    }
}

fn oznitelik(n: &Handle, a: &str) -> Option<String> {
    match &n.data {
        NodeData::Element { attrs, .. } => {
            attrs.borrow().iter().find(|x| x.name.local.as_ref().eq_ignore_ascii_case(a)).map(|x| x.value.to_string())
        }
        _ => None,
    }
}

fn atilir(a: &str) -> bool {
    matches!(a, "script" | "style" | "head" | "title" | "template" | "noscript" | "meta" | "link" | "svg" | "iframe")
}

fn blok_mu(a: &str) -> bool {
    matches!(
        a,
        "p" | "div"
            | "section"
            | "article"
            | "header"
            | "footer"
            | "nav"
            | "main"
            | "aside"
            | "figure"
            | "figcaption"
            | "form"
            | "fieldset"
            | "details"
            | "summary"
            | "address"
            | "center"
            | "hr"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "ul"
            | "ol"
            | "li"
            | "dl"
            | "dt"
            | "dd"
            | "blockquote"
            | "pre"
            | "table"
            | "thead"
            | "tbody"
            | "tfoot"
            | "tr"
            | "td"
            | "th"
            | "body"
            | "html"
    )
}

/// Satır içi etiket bile olsa içinde blok taşıyorsa blok gibi gezilir (`<span><div>…`).
fn blok_tasir(n: &Handle) -> bool {
    n.children.borrow().iter().any(|c| ad(c).is_some_and(|a| blok_mu(&a)) || blok_tasir(c))
}

/// Çocukları sırayla gezer: ardışık satır içi düğümler tek tampona toplanır, blok gelince satırlara akıtılır.
fn cocuklar(n: &Handle, bag: Bag, c: &mut Cikti) {
    let mut tampon = String::new();
    for ch in n.children.borrow().iter() {
        match ad(ch) {
            Some(a) if atilir(&a) => {}
            Some(a) if blok_mu(&a) || blok_tasir(ch) => {
                akit(&mut tampon, c);
                blok(ch, &a, bag, c);
            }
            _ => satir_ici(ch, bag, &mut tampon),
        }
    }
    akit(&mut tampon, c);
}

/// Tampondaki satır içi metni satırlara döker (`\n` yalnız `<br>`den gelir).
fn akit(tampon: &mut String, c: &mut Cikti) {
    for l in tampon.split('\n') {
        let l = l.trim();
        if !l.is_empty() {
            c.ekle(l.to_owned());
        }
    }
    tampon.clear();
}

/// Satır içi içeriği tek satır metne indirir (başlık, tablo hücresi): bloklar ve satır sonları boşluk olur.
fn duz_satir(n: &Handle, bag: Bag) -> String {
    let mut alt = Cikti { siki: true, ..Default::default() };
    cocuklar(n, bag, &mut alt);
    alt.bitir().join(" ")
}

fn blok(n: &Handle, a: &str, bag: Bag, c: &mut Cikti) {
    match a {
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let t = duz_satir(n, Bag { kalin_yok: true });
            if !t.is_empty() {
                c.bos();
                let seviye = usize::from(a.as_bytes()[1] - b'0');
                c.ekle(format!("{} {t}", "#".repeat(seviye)));
                c.bos();
            }
        }
        "ul" | "ol" => liste(n, a == "ol", bag, c),
        "blockquote" => {
            let mut alt = Cikti::default();
            cocuklar(n, bag, &mut alt);
            let satirlar = alt.bitir();
            if !satirlar.is_empty() {
                c.bos();
                for l in satirlar {
                    c.ekle(if l.is_empty() { ">".into() } else { format!("> {l}") });
                }
                c.bos();
            }
        }
        "pre" => {
            let mut t = String::new();
            ham_metin(n, &mut t);
            let t = t.replace("\r\n", "\n");
            let t = t.trim_matches('\n').trim_end();
            if !t.trim().is_empty() {
                c.bos();
                c.ekle("```".into());
                t.lines().for_each(|l| c.ekle(l.trim_end().to_owned()));
                c.ekle("```".into());
                c.bos();
            }
        }
        "table" => tablo(n, bag, c),
        "hr" => c.bos(),
        "p" | "dl" | "figure" | "details" => {
            c.bos();
            cocuklar(n, bag, c);
            c.bos();
        }
        // div, section, td ve satır içi etiketin içindeki bloklar: satırlar kendiliğinden ayrılır.
        _ => cocuklar(n, bag, c),
    }
}

fn liste(n: &Handle, sirali: bool, bag: Bag, c: &mut Cikti) {
    let mut no: usize = oznitelik(n, "start").and_then(|s| s.trim().parse().ok()).unwrap_or(1);
    let mut satirlar: Vec<String> = Vec::new();
    for li in n.children.borrow().iter().filter(|x| ad(x).as_deref() == Some("li")) {
        let mut alt = Cikti { siki: true, ..Default::default() };
        cocuklar(li, bag, &mut alt);
        let alt = alt.bitir();
        if alt.is_empty() {
            continue;
        }
        let imi = if sirali { format!("{no}. ") } else { "- ".to_owned() };
        for (i, l) in alt.into_iter().enumerate() {
            satirlar.push(match (i, l.is_empty()) {
                (0, _) => format!("{imi}{l}"),
                (_, true) => String::new(),
                _ => format!("  {l}"),
            });
        }
        no += 1;
    }
    if satirlar.is_empty() {
        return;
    }
    // İç içe listede (siki) boş satır konmaz; üst düzeyde liste önünde ve ardında ayrılır.
    c.bos();
    satirlar.into_iter().for_each(|l| c.ekle(l));
    c.bos();
}

fn tablo(n: &Handle, bag: Bag, c: &mut Cikti) {
    fn satirlari(n: &Handle, o: &mut Vec<Handle>) {
        for ch in n.children.borrow().iter() {
            match ad(ch).as_deref() {
                Some("tr") => o.push(ch.clone()),
                Some("thead" | "tbody" | "tfoot") => satirlari(ch, o),
                _ => {}
            }
        }
    }
    let mut trler = Vec::new();
    satirlari(n, &mut trler);
    let satirlar: Vec<Vec<String>> = trler
        .iter()
        .map(|tr| {
            tr.children
                .borrow()
                .iter()
                .filter(|h| matches!(ad(h).as_deref(), Some("td" | "th")))
                .map(|h| {
                    let baslik = ad(h).as_deref() == Some("th");
                    duz_satir(h, Bag { kalin_yok: bag.kalin_yok || baslik }).replace('|', "\\|")
                })
                .collect()
        })
        .filter(|s: &Vec<String>| !s.is_empty())
        .collect();
    let sutun = satirlar.iter().map(Vec::len).max().unwrap_or(0);
    if sutun == 0 {
        return;
    }
    // Düzen tablosu (e-posta, fatura): tek sütun ya da hücrede paragraf, liste, iç tablo. Hücreler sırayla blok
    // olarak yazılır; satır sonları korunur.
    if sutun == 1 || trler.iter().any(|tr| bloklu(tr, 0)) {
        for tr in &trler {
            for h in tr.children.borrow().iter().filter(|h| matches!(ad(h).as_deref(), Some("td" | "th"))) {
                cocuklar(h, bag, c);
            }
        }
        return;
    }
    c.bos();
    for (i, mut s) in satirlar.into_iter().enumerate() {
        s.resize(sutun, String::new());
        c.ekle(format!("| {} |", s.join(" | ")));
        if i == 0 {
            c.ekle(format!("|{}", "---|".repeat(sutun)));
        }
    }
    c.bos();
}

/// Hücrede birden çok paragraf ya da liste, iç tablo, alıntı, kod bloğu var mı (`n` satırın altındaki her şey).
fn bloklu(n: &Handle, mut p: usize) -> bool {
    fn say(n: &Handle, p: &mut usize) -> bool {
        n.children.borrow().iter().any(|ch| match ad(ch).as_deref() {
            Some("table" | "ul" | "ol" | "blockquote" | "pre") => true,
            Some("p" | "div" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6") => {
                *p += 1;
                *p > 1 || say(ch, p)
            }
            _ => say(ch, p),
        })
    }
    n.children
        .borrow()
        .iter()
        .filter(|h| matches!(ad(h).as_deref(), Some("td" | "th")))
        .any(|h| {
            p = 0;
            say(h, &mut p)
        })
}

/// `pre` içeriği: boşluklar olduğu gibi, `<br>` satır sonu.
fn ham_metin(n: &Handle, o: &mut String) {
    for ch in n.children.borrow().iter() {
        match &ch.data {
            NodeData::Text { contents } => o.push_str(&contents.borrow()),
            _ => match ad(ch).as_deref() {
                Some("br") => o.push('\n'),
                Some(a) if atilir(a) => {}
                _ => ham_metin(ch, o),
            },
        }
    }
}

/// Metni tampona boşluk toplayarak ekler: art arda boşluk tek olur, satır başında boşluk yazılmaz.
fn yaz(tampon: &mut String, s: &str) {
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !tampon.is_empty() && !tampon.ends_with([' ', '\n']) {
                tampon.push(' ');
            }
        } else {
            tampon.push(ch);
        }
    }
}

fn satir_ici(n: &Handle, bag: Bag, tampon: &mut String) {
    match &n.data {
        NodeData::Text { contents } => yaz(tampon, &contents.borrow()),
        NodeData::Element { .. } => {
            let Some(a) = ad(n) else { return };
            if atilir(&a) {
                return;
            }
            match a.as_str() {
                "br" => {
                    let t = tampon.trim_end_matches(' ').len();
                    tampon.truncate(t);
                    tampon.push('\n');
                }
                "img" => {
                    if let Some(alt) = oznitelik(n, "alt") {
                        yaz(tampon, &alt);
                    }
                }
                "strong" | "b" => {
                    let i = alt_metin(n, bag);
                    sar(tampon, &i, if bag.kalin_yok { "" } else { "**" });
                }
                "code" | "kbd" | "samp" | "tt" => {
                    let i = alt_metin(n, bag);
                    sar(tampon, &i, if i.contains('`') { "" } else { "`" });
                }
                "a" => {
                    let i = alt_metin(n, bag);
                    let href = oznitelik(n, "href").map(|h| h.trim().to_owned()).unwrap_or_default();
                    let mutlak = ["http://", "https://", "mailto:"].iter().any(|p| href.to_lowercase().starts_with(p));
                    let ic = i.trim();
                    let ayni = |a: &str, b: &str| a.trim_end_matches('/') == b.trim_end_matches('/');
                    let adres = href.strip_prefix("mailto:").unwrap_or(&href);
                    if !mutlak || ayni(ic, &href) || ayni(ic, adres) {
                        sar(tampon, &i, "");
                    } else if ic.is_empty() {
                        yaz(tampon, &href);
                    } else {
                        if i.starts_with(' ') {
                            yaz(tampon, " ");
                        }
                        tampon.push_str(&format!("{ic} ({href})"));
                        if i.ends_with(' ') {
                            yaz(tampon, " ");
                        }
                    }
                }
                _ => n.children.borrow().iter().for_each(|ch| satir_ici(ch, bag, tampon)),
            }
        }
        _ => {}
    }
}

fn alt_metin(n: &Handle, bag: Bag) -> String {
    let mut t = String::new();
    n.children.borrow().iter().for_each(|ch| satir_ici(ch, bag, &mut t));
    t
}

/// `i` içeriğini `isaret` ile sarar; baştaki ve sondaki boşluk işaretin dışında kalır (`**a **` bozuk Markdown olur).
fn sar(tampon: &mut String, i: &str, isaret: &str) {
    let ic = i.trim_matches(' ');
    // Satır sonu içeren sarma iki satıra bölünürdü: işaretsiz geçer.
    let isaret = if ic.contains('\n') { "" } else { isaret };
    if ic.is_empty() {
        if !i.is_empty() {
            yaz(tampon, " ");
        }
        return;
    }
    if i.starts_with(' ') {
        yaz(tampon, " ");
    }
    tampon.push_str(isaret);
    tampon.push_str(ic);
    tampon.push_str(isaret);
    if i.ends_with(' ') {
        yaz(tampon, " ");
    }
}
