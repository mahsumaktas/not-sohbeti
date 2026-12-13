//! Not metninin parçaları: işaretlenebilir madde, kod, bağlantı, gizli değer, başlık, imli ve numaralı madde, alıntı,
//! tablo. Ayrıca hatırlatma zamanı ve gün adları. Metin düz Markdown saklanır; biçim yalnız burada yorumlanır.

use jiff::{Span, Timestamp, ToSpan, ZonedDateTime, civil, tz::TimeZone};
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq)]
pub enum Satir<'a> {
    Duz(&'a str),
    /// `- [ ] süt` ya da `- [x] süt`; `no` metnin kaçıncı satırı olduğu.
    Madde {
        yapildi: bool,
        metin: &'a str,
        no: usize,
    },
    Kod(String),
    Baglanti(&'a str),
    /// IBAN, şifre gibi değerler: ekranda maskeli, istenince görünür.
    Gizli {
        etiket: &'a str,
        deger: &'a str,
        no: usize,
    },
    /// `# Başlık`, `## Alt başlık`: `seviye` 1-6.
    Baslik { seviye: u8, metin: &'a str },
    /// `- madde`, `* madde`, `• madde` (kutusuz); `girinti` her iki boşlukta bir artar.
    Imli { girinti: usize, metin: &'a str },
    /// `1. madde`; `no` yazılan numara.
    Numarali { girinti: usize, no: usize, metin: &'a str },
    /// `> alıntı`.
    Alinti(&'a str),
    /// Ardışık `|` satırları: satır satır hücreler; ilk satır başlıktır, ayraç satırı (`|---|`) yoktur.
    Tablo(Vec<Vec<String>>),
}

/// `- [ ] süt`, `* [x] süt`, `[ ] süt`: (yapıldı mı, metin, kutunun bayt konumu).
pub fn madde(l: &str) -> Option<(bool, &str, usize)> {
    let bas = l.len() - l.trim_start().len();
    let on = bas + if l[bas..].starts_with("- ") || l[bas..].starts_with("* ") { 2 } else { 0 };
    let y = match l.get(on..on + 3)? {
        "[ ]" => false,
        "[x]" | "[X]" => true,
        _ => return None,
    };
    Some((y, l[on + 3..].trim(), on))
}

fn iban(l: &str) -> bool {
    let s: String = l.chars().filter(|c| !c.is_whitespace()).collect();
    let b = s.as_bytes();
    (15..=34).contains(&b.len())
        && b[..2].iter().all(u8::is_ascii_uppercase)
        && b[2..4].iter().all(u8::is_ascii_digit)
        && b[4..].iter().all(u8::is_ascii_alphanumeric)
        && b[4..].iter().filter(|c| c.is_ascii_digit()).count() >= 10
}

const GIZLI_ETIKET: [&str; 6] = ["sifre", "parola", "pin", "password", "iban", "kart"];

/// Gizli satır: (etiket, değer). Her `:` denenir; "10:30 şifre: x" satırında etiket "10:30 şifre" olur. Etiket sözcüğü
/// biçim işaretinden de ayrılır: `**Şifre:**`, `__pin:__`, `(parola):`.
fn gizli(l: &str) -> Option<(&str, &str)> {
    if iban(l) {
        return Some(("", l.trim()));
    }
    l.match_indices(':').find_map(|(i, _)| {
        // Yapıştırılan biçim işaretleri (`**Şifre:** abc`, `` `abc` ``, tablo çizgisi) değere ve etikete girmez.
        let isaret = |c: char| c.is_whitespace() || matches!(c, '*' | '_' | '`' | '|');
        let (e, d) = (l[..i].trim_matches(isaret), l[i + 1..].trim_matches(isaret));
        let s = crate::sade(e);
        let etiketli = s.split(|c: char| !c.is_alphanumeric()).any(|w| GIZLI_ETIKET.iter().any(|g| w.starts_with(g)));
        (etiketli && !d.is_empty()).then_some((e, d))
    })
}

/// Satırın girinti düzeyi (iki boşluk ya da bir sekme = 1) ve girintisiz kalanı.
fn girintisiz(l: &str) -> (usize, &str) {
    let t = l.trim_start_matches([' ', '\t']);
    let g: usize = l[..l.len() - t.len()].chars().map(|c| if c == '\t' { 2 } else { 1 }).sum();
    (g / 2, t.trim_end())
}

/// Madde dışı biçimli satır: başlık, imli ya da numaralı madde, alıntı. Düz satırda `None`.
fn bicim(l: &str) -> Option<Satir<'_>> {
    let (girinti, t) = girintisiz(l);
    let girinti = girinti.min(6);
    if girinti == 0 {
        let n = t.chars().take_while(|c| *c == '#').count();
        if let Some(m) = t.get(n..).and_then(|r| r.strip_prefix(' ')).map(str::trim).filter(|m| !m.is_empty() && n <= 6) {
            return Some(Satir::Baslik { seviye: n as u8, metin: m });
        }
        if t.starts_with('>') {
            return Some(Satir::Alinti(t.trim_start_matches(['>', ' ']).trim_end()));
        }
    }
    for im in ["- ", "* ", "• "] {
        if let Some(m) = t.strip_prefix(im).map(str::trim).filter(|m| !m.is_empty()) {
            return Some(Satir::Imli { girinti, metin: m });
        }
    }
    let say = t.chars().take_while(char::is_ascii_digit).count();
    if (1..=3).contains(&say)
        && let Some(m) = t[say..].strip_prefix(". ").map(str::trim).filter(|m| !m.is_empty())
    {
        return Some(Satir::Numarali { girinti, no: t[..say].parse().ok()?, metin: m });
    }
    None
}

fn tablo_satiri(l: &str) -> bool {
    let t = l.trim();
    t.starts_with('|') && t.len() > 1 && t[1..].contains('|')
}

/// `| a | b |` satırının hücreleri; `\|` hücrede `|` olur.
fn hucreler(l: &str) -> Vec<String> {
    let t = l.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let t = if t.ends_with("\\|") { t } else { t.strip_suffix('|').unwrap_or(t) };
    let (mut o, mut h, mut c) = (Vec::new(), String::new(), t.chars().peekable());
    while let Some(k) = c.next() {
        match k {
            '\\' if c.peek() == Some(&'|') => {
                h.push('|');
                c.next();
            }
            '|' => o.push(std::mem::take(&mut h).trim().to_owned()),
            _ => h.push(k),
        }
    }
    o.push(h.trim().to_owned());
    o
}

fn ayrac_satiri(h: &[String]) -> bool {
    h.iter().all(|x| {
        let x = x.trim_matches(':');
        !x.is_empty() && x.chars().all(|c| c == '-')
    })
}

/// Biriken `|` satırlarını tablo yapar; tek satır tablo olmaz (düz kalır).
fn tablo_bitir<'a>(biriken: &mut Vec<&'a str>, o: &mut Vec<Satir<'a>>) {
    let satirlar = std::mem::take(biriken);
    let mut rows: Vec<Vec<String>> = satirlar.iter().map(|l| hucreler(l)).filter(|h| !ayrac_satiri(h)).collect();
    if satirlar.len() < 2 || rows.is_empty() {
        o.extend(satirlar.into_iter().map(Satir::Duz));
        return;
    }
    let sutun = rows.iter().map(Vec::len).max().unwrap_or(0);
    rows.iter_mut().for_each(|r| r.resize(sutun, String::new()));
    o.push(Satir::Tablo(rows));
}

/// `**kalın**` işaretlerini kaldırır: (gösterilen metin, kalın bayt aralıkları). İşaret iç boşlukla başlamaz ya da
/// bitmezse (`2 ** 3 ** 4`) olduğu gibi kalır.
pub fn kalin_ayir(s: &str) -> (String, Vec<std::ops::Range<usize>>) {
    if !s.contains("**") {
        return (s.to_owned(), Vec::new());
    }
    let (mut metin, mut kalin, mut i) = (String::with_capacity(s.len()), Vec::new(), 0);
    while i < s.len() {
        let r = &s[i..];
        let ic = r.strip_prefix("**").filter(|a| a.chars().next().is_some_and(|c| !c.is_whitespace()));
        let kapan = ic.and_then(|a| {
            a.match_indices("**").find(|(j, _)| *j > 0 && a[..*j].chars().next_back().is_some_and(|c| !c.is_whitespace()))
        });
        if let (Some(a), Some((j, _))) = (ic, kapan) {
            kalin.push(metin.len()..metin.len() + j);
            metin.push_str(&a[..j]);
            i += 2 + j + 2;
        } else {
            let c = r.chars().next().unwrap_or_default();
            metin.push(c);
            i += c.len_utf8();
        }
    }
    (metin, kalin)
}

pub fn coz(metin: &str) -> Vec<Satir<'_>> {
    let mut o = Vec::new();
    let mut kod: Option<Vec<&str>> = None;
    let mut tablo: Vec<&str> = Vec::new();
    for (no, l) in metin.lines().enumerate() {
        // Gizlilik biçimden önce gelir: madde, kod ya da bağlantı satırındaki şifre de maskeli durur.
        if let Some((etiket, deger)) = gizli(l) {
            tablo_bitir(&mut tablo, &mut o);
            if let Some(k) = kod.as_mut().filter(|k| !k.is_empty()) {
                o.push(Satir::Kod(k.join("\n")));
                k.clear();
            }
            o.push(Satir::Gizli { etiket, deger, no });
            continue;
        }
        if l.trim_start().starts_with("```") {
            tablo_bitir(&mut tablo, &mut o);
            match kod.take() {
                Some(k) if !k.is_empty() => o.push(Satir::Kod(k.join("\n"))),
                Some(_) => {}
                None => kod = Some(Vec::new()),
            }
            continue;
        }
        if let Some(k) = &mut kod {
            k.push(l);
            continue;
        }
        if tablo_satiri(l) {
            tablo.push(l);
            continue;
        }
        tablo_bitir(&mut tablo, &mut o);
        let t = l.trim();
        o.push(if let Some((yapildi, metin, _)) = madde(l) {
            Satir::Madde { yapildi, metin, no }
        } else if let Some(k) = t.strip_prefix("$ ") {
            Satir::Kod(k.into())
        } else if (t.starts_with("https://") || t.starts_with("http://")) && !t.contains(' ') {
            Satir::Baglanti(t)
        } else if let Some(b) = bicim(l) {
            b
        } else {
            Satir::Duz(l)
        });
    }
    tablo_bitir(&mut tablo, &mut o);
    if let Some(k) = kod.filter(|k| !k.is_empty()) {
        o.push(Satir::Kod(k.join("\n")));
    }
    o
}

/// (yapılan, toplam) madde sayısı: ekranda kutusuyla görünen maddeler (kod bloğu ve gizli satır sayılmaz).
pub fn sayac(metin: &str) -> (usize, usize) {
    say(&coz(metin))
}

/// Ayrıştırılmış satırlarda (yapılan, toplam) madde sayısı.
pub fn say(satirlar: &[Satir]) -> (usize, usize) {
    satirlar.iter().fold((0, 0), |(y, t), s| match s {
        Satir::Madde { yapildi, .. } => (y + usize::from(*yapildi), t + 1),
        _ => (y, t),
    })
}

/// `no`. satırdaki maddenin yalnız baştaki kutusunu çevirir; öteki baytlar ve satır sonları olduğu gibi kalır.
pub fn isaretle(metin: &str, no: usize) -> String {
    let cevir = |(i, l): (usize, &str)| match madde(l).filter(|_| i == no) {
        Some((y, _, on)) => format!("{}{}{}", &l[..on], if y { "[ ]" } else { "[x]" }, &l[on + 3..]),
        None => l.to_owned(),
    };
    metin.split_inclusive('\n').enumerate().map(cevir).collect()
}

pub fn maske(deger: &str) -> String {
    let c: Vec<char> = deger.chars().filter(|c| !c.is_whitespace()).collect();
    if iban(deger) {
        let son: String = c[c.len() - 4..].iter().collect();
        let bas: String = c[..4].iter().collect();
        format!("{bas} •••• •••• •••• •••• {son}")
    } else {
        "•".repeat(c.len().clamp(6, 12))
    }
}

/// Gizli satırların değerini `[gizli]` yapar; `acik(satır no)` olanlar olduğu gibi kalır. Maskelenecek satır yoksa
/// metnin kendisi döner (kopya yok).
pub fn maskele(metin: &str, acik: impl Fn(usize) -> bool) -> Cow<'_, str> {
    let kapali = |no: usize, l| gizli(l).filter(|_| !acik(no));
    if !metin.lines().enumerate().any(|(no, l)| kapali(no, l).is_some()) {
        return Cow::Borrowed(metin);
    }
    let satirlar: Vec<Cow<str>> = metin
        .lines()
        .enumerate()
        .map(|(no, l)| match kapali(no, l) {
            Some(("", _)) => "[gizli]".into(),
            Some((e, _)) => format!("{e}: [gizli]").into(),
            None => l.into(),
        })
        .collect();
    Cow::Owned(satirlar.join("\n"))
}

// ---------------------------------------------------------------- Zaman

const AYLAR: [&str; 12] =
    ["Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım", "Aralık"];
const GUNLER: [&str; 7] = ["Pazartesi", "Salı", "Çarşamba", "Perşembe", "Cuma", "Cumartesi", "Pazar"];

fn yerel(ms: i64) -> ZonedDateTime {
    Timestamp::from_millisecond(ms).unwrap_or_default().to_zoned_datetime(TimeZone::system())
}

pub fn simdi() -> ZonedDateTime {
    ZonedDateTime::now()
}

/// "Bugün", "Dün", "12 Kasım", "12 Kasım 2025".
pub fn gun(ms: i64, bugun: civil::Date) -> String {
    let g = yerel(ms).date();
    if g == bugun {
        return "Bugün".into();
    }
    if bugun.yesterday().ok() == Some(g) {
        return "Dün".into();
    }
    let ay = AYLAR[(g.month() - 1) as usize];
    if g.year() == bugun.year() { format!("{} {ay}", g.day()) } else { format!("{} {ay} {}", g.day(), g.year()) }
}

pub fn saat(ms: i64) -> String {
    yerel(ms).strftime("%H:%M").to_string()
}

/// Hatırlatma rozeti: "16:45", "Yarın 09:00", "Perşembe 14:30", "12 Kasım 10:00".
pub fn ne_zaman(ms: i64, simdi: &ZonedDateTime) -> String {
    let z = yerel(ms);
    let fark = (z.date() - simdi.date()).get_days();
    let gun = match fark {
        0 => String::new(),
        1 => "Yarın ".into(),
        2..=6 => format!("{} ", GUNLER[z.weekday().to_monday_zero_offset() as usize]),
        _ => format!("{} {} ", z.day(), AYLAR[(z.month() - 1) as usize]),
    };
    format!("{gun}{}", z.strftime("%H:%M"))
}

pub fn tarih(z: &ZonedDateTime) -> String {
    format!(
        "{} {} {} {}, saat {}",
        z.day(),
        AYLAR[(z.month() - 1) as usize],
        z.year(),
        GUNLER[z.weekday().to_monday_zero_offset() as usize],
        z.strftime("%H:%M")
    )
}

/// Sözcük bir ay adıysa (ekiyle: "kasımda", "şubatın") sırası. İşaretli harf ayınkiyle uyuşmalı ("nişan" Nisan değil),
/// ek tanıdık olmalı ("martı" Mart değil); işaretsiz yazım kabul ("kasim").
fn ay(w: &str) -> Option<usize> {
    const EK: [&str; 18] = [
        "", "a", "e", "da", "de", "ta", "te", "dan", "den", "tan", "ten", "in", "un", "nin", "nun", "daki", "deki",
        "ki",
    ];
    let w: Vec<char> = w.to_lowercase().chars().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).collect();
    AYLAR.iter().position(|a| {
        let a: Vec<char> = a.to_lowercase().chars().collect();
        let harf = |(c, m): (&char, &char)| c == m || c.is_ascii() && crate::sade(&m.to_string()) == c.to_string();
        let ek: String = w.iter().skip(a.len()).collect();
        w.len() >= a.len() && w.iter().zip(&a).all(harf) && EK.contains(&crate::sade(&ek).as_str())
    })
}

/// Sorgudaki zaman sözcüğü mü (tarihi yerelde çözdüğümüz için anahtar kelimelerden atılır).
pub fn tarih_sozu(w: &str) -> bool {
    ["bugun", "dun", "gecen", "bu", "hafta", "ay", "yil", "sene", "evvelki", "onceki"]
        .contains(&crate::sade(w).as_str())
        || ay(w).is_some()
}

/// "bugün", "dün", "bu hafta", "geçen hafta", "bu ay", "geçen ay", "bu yıl", "geçen yıl", "kasım" → tarih aralığı.
pub fn donem(s: &str, simdi: &ZonedDateTime) -> Option<(civil::Date, civil::Date)> {
    let (s_ilk, s) = (s, crate::sade(s));
    let w: Vec<&str> = s.split(|c: char| !c.is_alphanumeric()).filter(|x| !x.is_empty()).collect();
    let var = |a: &str, b: &str| w.windows(2).any(|x| x[0] == a && x[1] == b);
    let b = simdi.date();
    let pzt = b.checked_sub((b.weekday().to_monday_zero_offset() as i64).days()).ok()?;
    let ay1 = b.first_of_month();
    let gecen_ay = ay1.checked_sub(1.month()).ok()?;
    let yil1 = civil::Date::new(b.year(), 1, 1).ok()?;
    Some(if w.contains(&"bugun") {
        (b, b)
    } else if w.contains(&"dun") {
        let d = b.yesterday().ok()?;
        (d, d)
    } else if var("bu", "hafta") {
        (pzt, b)
    } else if var("gecen", "hafta") {
        (pzt.checked_sub(7.days()).ok()?, pzt.yesterday().ok()?)
    } else if var("bu", "ay") {
        (ay1, b)
    } else if var("gecen", "ay") {
        (gecen_ay, gecen_ay.last_of_month())
    } else if var("bu", "yil") || var("bu", "sene") {
        (yil1, b)
    } else if var("gecen", "yil") || var("gecen", "sene") {
        (civil::Date::new(b.year() - 1, 1, 1).ok()?, yil1.yesterday().ok()?)
    } else {
        let ay = s_ilk.split(|c: char| !c.is_alphanumeric()).find_map(ay)? as i8 + 1;
        let yil = if ay > b.month() { b.year() - 1 } else { b.year() };
        let d = civil::Date::new(yil, ay, 1).ok()?;
        (d, d.last_of_month())
    })
}

/// "16:45", "yarın 9", "perşembe 14:30", "12.12 10:00", "+30 dk", "2 sa", "2026-12-12 10:00".
pub fn zaman_coz(s: &str, simdi: &ZonedDateTime) -> Option<i64> {
    let s = crate::sade(s);
    let mut w: Vec<&str> = s.split_whitespace().collect();
    // Göreli: "+30 dk", "30dk", "2 saat"
    let t = s.trim_start_matches('+').replace(' ', "");
    for (son, dk) in [("dakika", 1), ("dk", 1), ("saat", 60), ("sa", 60)] {
        if let Some(n) = t.strip_suffix(son).and_then(|n| n.parse::<i64>().ok()) {
            let sure = Span::new().try_minutes(n.checked_mul(dk)?).ok()?;
            return simdi.checked_add(sure).ok().map(|z| z.timestamp().as_millisecond());
        }
    }
    // "yarın saat 9": ayrı yazılan "saat" sözcüğü atlanır.
    w.retain(|x| *x != "saat");
    let mut gun = simdi.date();
    let mut gun_verildi = false;
    if let Some(&ilk) = w.first() {
        let g = match ilk {
            "bugun" => Some(gun),
            "yarin" => gun.tomorrow().ok(),
            _ => GUNLER.iter().position(|x| crate::sade(x) == ilk).and_then(|i| {
                let bugun = gun.weekday().to_monday_zero_offset() as i64;
                let fark = (i as i64 - bugun).rem_euclid(7);
                gun.checked_add(if fark == 0 { 7 } else { fark }.days()).ok()
            }),
        };
        let g = g.or_else(|| {
            let p: Vec<&str> = ilk.split(['.', '/', '-']).collect();
            match p[..] {
                [y, a, d] if y.len() == 4 => civil::Date::new(y.parse().ok()?, a.parse().ok()?, d.parse().ok()?).ok(),
                [d, a, y] => civil::Date::new(y.parse().ok()?, a.parse().ok()?, d.parse().ok()?).ok(),
                [d, a] if !w.is_empty() && w.len() > 1 => {
                    civil::Date::new(gun.year(), a.parse().ok()?, d.parse().ok()?).ok()
                }
                _ => None,
            }
        });
        if let Some(g) = g {
            gun = g;
            gun_verildi = true;
            w.remove(0);
        }
    }
    let (sa, dk) = match w.first() {
        Some(x) => {
            let x = x.trim_start_matches("saat");
            let (a, b) = x.split_once([':', '.']).unwrap_or((x, "0"));
            (a.parse::<i8>().ok()?, b.parse::<i8>().ok()?)
        }
        None if gun_verildi => (9, 0),
        None => return None,
    };
    let z = gun.to_datetime(civil::Time::new(sa, dk, 0, 0).ok()?).to_zoned_datetime(simdi.time_zone().clone()).ok()?;
    let z = if !gun_verildi && z <= *simdi { z.checked_add(1.day()).ok()? } else { z };
    Some(z.timestamp().as_millisecond())
}

// ---------------------------------------------------------------- Satır içi etiket

/// Metindeki `#etiket` ve `#üst/alt` sözcükleri (kod bloğu ve `$` satırları hariç), yazıldığı gibi, tekrarsız.
/// Etiket harfle başlar; `#123`, `#` ve `a#b` etiket değildir.
pub fn etiketler(metin: &str) -> Vec<String> {
    let mut o: Vec<String> = Vec::new();
    let mut kod = false;
    for l in metin.lines() {
        if l.trim_start().starts_with("```") {
            kod = !kod;
            continue;
        }
        if kod || l.trim_start().starts_with("$ ") {
            continue;
        }
        for w in l.split_whitespace() {
            let Some(e) = w.strip_prefix('#') else { continue };
            let e: String = e.chars().take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '/')).collect();
            let e = e.trim_end_matches(['/', '-', '_']);
            let tam = e.split('/').all(|s| s.chars().next().is_some_and(char::is_alphabetic));
            if tam && !o.iter().any(|x| crate::sade(x) == crate::sade(e)) {
                o.push(e.to_owned());
            }
        }
    }
    o
}

/// `ara` (sade) etiketi ya da altındaki etiketlerden birini taşıyor mu; `ara` boşsa herhangi bir etiket.
pub fn etiket_var(metin: &str, ara: &str) -> bool {
    etiketler(metin).iter().any(|t| {
        let t = crate::sade(t);
        ara.is_empty() || t == ara || t.starts_with(&format!("{ara}/"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parcalar() {
        let m = "Akşam market\n- [x] Süt\n- [ ] Ekmek\nhttps://ornek.com/a\n$ ls -la\nŞifre: abc123\nTR42 0006 2000 1234 5678 9012 34";
        let p = coz(m);
        assert_eq!(p[0], Satir::Duz("Akşam market"));
        assert_eq!(p[1], Satir::Madde { yapildi: true, metin: "Süt", no: 1 });
        assert_eq!(p[3], Satir::Baglanti("https://ornek.com/a"));
        assert_eq!(p[4], Satir::Kod("ls -la".into()));
        assert!(matches!(p[5], Satir::Gizli { deger: "abc123", .. }));
        assert!(matches!(p[6], Satir::Gizli { etiket: "", .. }));
        assert_eq!(sayac(m), (1, 2));
        assert!(isaretle(m, 2).contains("- [x] Ekmek"));
        assert!(!maskele(m, |_| false).contains("abc123") && !maskele(m, |_| false).contains("9012"));
        assert!(maskele(m, |no| no == 5).contains("abc123") && !maskele(m, |no| no == 5).contains("9012"));
        assert_eq!(maske("TR42 0006 2000 1234 5678 9012 34"), "TR42 •••• •••• •••• •••• 1234");
        assert_eq!(coz("```\na\nb\n```"), [Satir::Kod("a\nb".into())]);
    }

    #[test]
    fn etiketler_cikar() {
        let m = "toplantı #iş, #ev/mutfak! rengi #123 #fff? a#b # tek\n```\n#include\n```\n$ echo #x\nhttps://a.b/#bolum #İŞ #ev/";
        assert_eq!(etiketler(m), ["iş", "ev/mutfak", "fff", "ev"]);
        assert!(etiket_var(m, "ev") && etiket_var(m, "ev/mutfak") && etiket_var(m, "is") && etiket_var(m, ""));
        assert!(!etiket_var(m, "mutfak") && !etiket_var(m, "include") && !etiket_var("düz", ""));
    }

    #[test]
    fn zamanlar() {
        let s: ZonedDateTime = "2026-12-10T15:00:00+03:00[+03:00]".parse().unwrap_or_else(|_| ZonedDateTime::now());
        let z = |x: &str| {
            zaman_coz(x, &s).map(|m| yerel(m).with_time_zone(s.time_zone().clone()).strftime("%F %H:%M").to_string())
        };
        assert_eq!(z("16:45").as_deref(), Some("2026-12-10 16:45"));
        assert_eq!(z("14:00").as_deref(), Some("2026-12-11 14:00"));
        assert_eq!(z("yarın 9").as_deref(), Some("2026-12-11 09:00"));
        assert_eq!(z("Cuma 10:30").as_deref(), Some("2026-12-11 10:30"));
        assert_eq!(z("perşembe 14:30").as_deref(), Some("2026-12-17 14:30"));
        assert_eq!(z("+30 dk").as_deref(), Some("2026-12-10 15:30"));
        assert_eq!(z("12.12 10:00").as_deref(), Some("2026-12-12 10:00"));
        assert_eq!(z("yarın").as_deref(), Some("2026-12-11 09:00"));
        assert_eq!(z("abc"), None);
        let d = |x: &str| donem(x, &s).map(|(a, b)| format!("{a} {b}"));
        assert_eq!(d("geçen ay ev giderleri").as_deref(), Some("2026-11-01 2026-11-30"));
        assert_eq!(d("bu hafta").as_deref(), Some("2026-12-07 2026-12-10"));
        assert_eq!(d("Kasım faturaları").as_deref(), Some("2026-11-01 2026-11-30"));
        assert_eq!(d("dün ne yazdım").as_deref(), Some("2026-12-09 2026-12-09"));
        assert_eq!(d("fatura"), None);
    }
}
