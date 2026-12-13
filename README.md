# Not Sohbeti

Sohbet görünümlü, çevrimdışı, nano not defteri; istenirse yerel ya da bulut yapay zekâ. Rust; ekran GPUI
(`gpui-kit`), tarih için jiff. Pencere sistemin açık/koyu temasına uyar, zemin yarı saydam bulanıktır, başlık
çubuğu şeffaftır. İmleç yanıp sönmez: boşta hiç çizim yapmaz. %100 Rust: ağ, Anahtar Zinciri, bildirim, Apple
Intelligence, Touch ID ve menü çubuğu süreç içinden (curl, security, osascript, open ve Swift yardımcı yok).

Uygulama 8,3 MB; açıkken 30-40 MB bellek (10.000 notla 40 MB), açılış ~0,15 sn, boşta işlemci 0.

## Kurulum

macOS 26 ve Apple Silicon gerekir. [Sürümler](../../releases) sayfasından `Not-Sohbeti.zip` dosyasını indirip açın,
`Not Sohbeti.app`'i Uygulamalar klasörüne taşıyın. Uygulama Apple'a kayıtlı bir geliştirici imzası taşımaz: ilk
açılışta sağ tık → Aç deyin (ya da Sistem Ayarları → Gizlilik ve Güvenlik → "Yine de Aç"). Kaynaktan derlemek için
aşağıdaki komutlara bakın.

## Kullanım

Katmanlar: `cekirdek.rs` durum ve iş mantığı (çerçevesiz; `U::guncelle(M)` bir `Etki` listesi döndürür),
`gorunum.rs` ekranın çerçevesiz anlatımı (testler görünür metni buradan okur), `ekran.rs` GPUI çizimi ve etkilerin
yürütülmesi (pano, ağ, zamanlayıcı, pencere), `sistem.rs` macOS parçaları (genel kısayol, menü çubuğu,
Touch ID; hepsi `Komut` olarak ekrana akar), `ag.rs` HTTP istemcisi, `bildirim.rs` bildirim.

- Düz yazı + Enter not olur (Shift+Enter alt satır). `\` ile başlarsa ön ek sayılmaz.
- Üstte kategori sekmeleri (⌘0 Tümü, ⌘1-9), altında sabitlenen notlar, akış gün gün ayrılır.
- Sekmeye (Tümü dışında) sağ tık: Yeniden adlandır (`:ad`), Simge değiştir (`:simge 🛒`, emoji seçicisi açılır), Sola/Sağa
  taşı (`:tasi sol|sag`, ⌘1-9 yeni sırayı izler), Sil (`:katsil`, `:geri` ile geri gelir), Varsayılan yap (Tümü'den sonra ilk sekme olur, uygulama onunla açılır).
- `- [ ] süt` satırları balonun içinde tıklanıp işaretlenir; sayaç "1/3 tamamlandı" gösterir.
- 5 görünen satırdan uzun not katlı gelir (tablo satırları ve kod satırları ayrı sayılır); "devamı" açar, "daralt" kapatır. Seçili, düzenlenen ve aramada eşleşmesi katlı kısımda kalan not açık görünür; açık/katlı durumu kalıcı değildir.
- Başka uygulamadan biçimli metin (tablo, başlık, madde, alıntı, kalın) kopyalayıp ⌘V ya da `:pano` ile yapıştırınca biçim korunur: not düz Markdown saklanır (`#` başlık, `- ` madde, `1. ` numaralı madde, `> ` alıntı, `| a | b |` tablo, `**kalın**`), balonda biçimli görünür. Panoda HTML yoksa düz metin yapışır.
- `https://…` tek satır bağlantı olur; ` ``` ` blokları ve `$ komut` satırları "Kopyala" düğmeli kod kutusu;
  IBAN ve `şifre:` / `parola:` / `pin:` satırları (`**Şifre:**` gibi biçimli de) maskeli durur ("Göster", "Kopyala"). Yapay zekâya maskeli gider.
- `?söz` canlı arar, eşleşen yer vurgulanır. Yapay zekâ açıkken Enter anlamsal arar ("?geçen ay ev giderleri"):
  modele yalnız sorgu gider, notlar gitmez.
- `#ad` kategoriye geçer ya da açar; `:komut` listesi açıklamalı açılır (oklar, Tab, Enter):
  `:duzenle :sil :kopyala :sabitle :hatirlat 16:45|yarın 9|cuma 14:30|+30 dk
  :listele :duzelt :sor soru :geri :getir :cop :bosalt :ad Yeni :katsil :simge 🛒 :ayarlar :tema :tasi sol|sag :disa-aktar :pano
  :yedekle klasör :serit :zaman`. Kısaltma yeter (`:d`).
  Not komutları seçili nota (seçildiği arama kapansa da), seçim yoksa son nota uygulanır; nota tıklamak seçer.
  Düzenleme sürerken sekme değişirse düzenleme önce kaydedilir.
- Hatırlatma: zamanı gelince macOS bildirimi (`.app` paketinde; uygulama öndeyken alt satırda da çıkar). Bildirim
  gösterilemezse (izin yok, eklenemedi) ya da uygulama kapalıyken geçtiyse ana ekranda bantta "Tamam" (ya da Esc) ile
  okunana kadar durur. Beklerken tek iş parçacığı uyur, işlemci yine 0. Hatırlatma bir kez çalar.
- Genel kısayol ⌃⌥N: her uygulamadan pencereyi öne getirir. Kırmızı düğme çıkış değildir (hatırlatmalar sürsün);
  çıkış ⌘Q ya da menü çubuğu simgesindeki "Çık". Menü çubuğu simgesi (📝): aç, en yakın 3 hatırlatma, çık.
- Akıllı listeler: `?acik` (işaretsiz maddeler, hangi nottan), `?hatirlatma` (bekleyenler, sıralı), `?bugun`.
- `#etiket` ve `#üst/alt` not metninin içinde etiket olur; `?#ev` etikete ve altındakilere göre süzer, `?#` etiketlileri.
- Pencereye `.txt`/`.md` dosyası bırakınca arkada okunur, içeriği not olur (yalnız normal dosya, dosya başına
  1 MiB, bırakmada toplam 16 MiB; not günlüğü ya da yedeği alınmaz); görselde not dosya yolunu taşır. Metin bırakma
  GPUI'de yok: `:pano` panodaki metni not yapar.
- `:yedekle klasör` günlüğün atomik kopyasını yazar, var olan dosyayı ezmez. Günlüğün herhangi bir sürümünde gizli içerik varsa önce kimlik sorar.
- `#gizli` kategorisi ve gizli satırlar (şifre, parola, PIN, IBAN, kart; madde, kod ve bağlantı satırında da) "Göster"
  ile Touch ID (yoksa cihaz parolası) sorar. Gizlilik kararı tek yerdedir (`U::cikis`): kilitliyken aranmaz; bildirimde,
  menüde, şeritte ve zaman makinesinde yalnız "🔒 Gizli not" yazar (hatırlatmanın varlığı ve saati görünür); dışa
  aktarılmaz, yapay zekâya gitmez; gizli satırlar her çıkışta `[gizli]` olur. Bir kez gizli olan not, kategorisi
  değişse de gizli kalır. Pencere kapanınca yeniden kilitlenir; notun kilidi kapanınca satır izinleri de kapanır.
  Gizli kategoride başlayan taslak sekme değişse de gizli yazılır. Kaydedilemeyen gizli taslak ve kilitlenen notun açık
  düzenlemesi girişten kalkar; boş satırda Enter kimlik sorup geri getirir.
- Esc: önce yapay zekâ kartını ya da öneriyi kapatır, sonra satırı temizler, çöpten ya da zaman makinesinden
  çıkar, en son pencereyi hep üstte duran ince şeride indirir (⌘J).
- `:zaman` defteri baştan oynatır; silinen ya da değişen not soluk görünür, tıklanınca o hâliyle geri gelir. Son 200 not
  tek satırlık önizlemeyle listelenir, yalnız görünen satırlar çizilir.

## Yapay zekâ (isteğe bağlı, varsayılan kapalı)

`:ayarlar` ya da ⌘, ile açılır.

- **Yerel:** Apple Intelligence (macOS 26+, fm-rs ile süreç içinde; macOS 26 altında uygulama açılmaz), Ollama (`localhost:11434`), LM Studio
  (`localhost:1234`). Kurulu modeller ve boyutları kendiliğinden listelenir.
- **Bulut:** OpenAI, Anthropic. Anahtar macOS Anahtar Zinciri'ne
  yazılır, "Modelleri getir" sağlayıcının güncel listesini çeker (24 saat önbellek), listeden seçilir.
- `:listele` notu işaretlenebilir listeye, `:duzelt` düzeltilmiş hâle ve kısa özete çevirir; ikisi de önce
  öneri kartı gösterir, onaysız nota dokunmaz. Kart yalnız görünürken onaylanır (şerit ve zaman makinesinde değil);
  dayandığı not çöpe atılır ya da gizlenirse kapanır. Yarım, bozuk ya da uzunluk sınırında kesilen cevap hata olur.
  `:sor` en ilgili 12 notla cevaplar, dayandığı notları gösterir; çöpte çalışmaz.
- Yeni not yazılınca kategori ve hatırlatma önerisi: varsayılan kapalı, ayarlarda "Kategori önerisi" ile açılır;
  yalnız yerel modelde (notlar Mac'ten çıkmaz). Tab uygular.
- Bulut kullanılırken üstte sarı şerit (şerit ve zaman makinesinde alt satır) neyin gittiğini söyler. `#gizli`
  kategorisi ve gizli satırlar gitmez; `:sor` bulutta soruyla eşleşen not yoksa hiçbir not göndermez.
- Ağ isteğini `ag.rs` yapar (std soket + macOS Secure Transport, sistem kökleri); anahtar yalnız istek başlığında
  bellektedir. Cevap akarak gelir, Esc soketi kapatıp anında keser; 3 sn bağlanma ve toplam zaman aşımı var.
  Yapay zekâ kapalıyken hiçbir ağ çağrısı ve iş parçacığı yok.

## Veri

Notlar `~/Library/Application Support/app.not-sohbeti/notlar.txt` dosyasının sonuna satır satır eklenir,
eski satır ezilmez (durum alanı: `bayrak;hatırlatma`, bayrak bit 2 gizli; eski sürümün tekrar alanı yok sayılır; her yazma `#n` işlem satırıyla başlar,
yarım ya da başlığı bozuk işlem bütünüyle atlanır, sonraki işlem etkilenmez; eski satırlar aynen okunur; açılışta satır satır işlenir). Okunamayan kayıt açılışta
bildirilir. Diske indirme (`fsync`), `:bosalt` sıkıştırması, yedekler, dışa aktarma ve Anahtar Zinciri tek, sıralı arka
iş kuyruğunda yürür; arayüz beklemez, sonuç gelince güncellenir. `yedekler/` haftanın her günü için bir kopya
(okunamayan kayıt taşıyan günlük sağlam kopyanın üstüne yazılmaz, `<gün>-bozuk.txt` olur);
`:bosalt` sonrası silinen not bu yedeklerde en çok 7 gün
durur. Klasör 0700, dosyalar 0600; içerik şifreli değildir. Yapay zekâ ayarı `zeka.txt` (anahtar değil). Sekme sırası ve simgeleri `kategoriler.txt` (satır başına `ad ⇥ simge`, varsayılan kategoride üçüncü sütun `1`;
yoksa ya da bozuksa sıra ilk nota göredir, notu kalmayan kategori `:geri` için yerini ve simgesini korur, liste 100 satırı aşınca sondan düşer).

## Derleme

```
cargo build --release
cargo run --example paketle                              # dagitim/Not Sohbeti.app
cargo test && cargo clippy --all-targets                 # testler pencere açmaz
cargo run --release --example goruntu -- <dizin>         # ekransız PNG: koyu, açık, ayar, öneri (Metal gerekir)
cargo test --test zeka -- --ignored                      # localhost:1234'te sahte sunucuyla, gerçek model, Apple modeli
```
