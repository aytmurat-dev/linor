# DECISIONS

## Toolchain

Phase 1 kodi bulutdagi Linux konteynerida yozildi, Windows kompyuterida emas.

| Vosita | Versiya | Izoh |
| --- | --- | --- |
| OS | Ubuntu 24.04 x64 | Windows mashinasi yo'q |
| Rust | 1.97.0 stable | target `x86_64-pc-windows-msvc` o'rnatilgan, lekin linker/SDK yo'q |
| Windows yig'ish | `x86_64-pc-windows-gnu`, mingw-w64 | C.3 dagi Visual Studio Build Tools o'rniga, faqat shu konteynerda |
| Windows testlari | Wine 9.0 | haqiqiy Windows 11 o'rnini bosmaydi |
| Node.js | 22.24.0 | |
| pnpm | 10.28.0 | |
| PowerShell | 7.7.1 | `check.ps1` 5.1 da ham ishlaydigan sintaksisda yozilgan |

## Phase 0 holati

Stage 0.1 ning 1–10-pointlari bajarildi. Stage 0.2–0.9 (haqiqiy Windows va VM talab qiladigan sinovlar)
**bajarilmagan**; loyiha egasi to'g'ridan-to'g'ri Phase 1 ni bajarishni topshirgan. Phase 1 kodi
Phase 0 matnida ko'rsatilgan usullarga tayanadi, natijalar esa tasdiqlanmagan. Ro'yxat: `docs/BLOCKERS.md`.

## Point bo'yicha qarorlar

| Point | Hujjatdagi | Ishlatilgan | Sabab |
| --- | --- | --- | --- |
| 1.1.4 | `rand::rngs::OsRng` | `rand::rngs::SysRng` | rand 0.10 da nomi o'zgargan, xulqi bir xil |
| 1.1.8 | `lock`: `on`, `title`, `text` | qo'shimcha `pc_name` maydoni | 1.5.8 qulf ekranida `pc_name`ni talab qiladi (A.3.4) |
| 1.1.11 | eng yangi `typescript` (7.x) | `typescript` 6.0.x | `typescript-eslint` TypeScript 7 ni qo'llamaydi |
| 1.2.3, E.3.9 | `open_stream` avval javobni kutadi | yuklash buyruqlari (`update.put`, `demo.frames`) uchun alohida `open_upload` Phase 3 da qo'shiladi | E.3.9 da server yuklash tugagach javob beradi; 1.2.3 bilan zid, E bo'lim ustun (A.3.4) |
| 1.2.2 | iroh 1.x | `=1.7.0`, `default-features = false`, `tls-ring` | Stage 0.2 o'tkazilmagan; `clear_ip_transports`, `bind_addr`, `RelayMode::Disabled` loopback testlarida tekshirildi |
| 1.3.2, B.7 | eng yangi `windows` | `windows` 0.62.2 | iroh ishlatadigan versiya bilan bir xil, ikki nusxa yig'ilmaydi |
| 1.3.6 | hodisa yaratiladi | hodisa allaqachon bo'lsa, avval eski agentga to'xtash signali beriladi | yiqilgan launcher'dan qolgan agent portlarni band qilib turmasin |
| 1.3.6 | hodisa nomi `Global\LinorAgentStop` | nom begona akkaunt qo'lida bo'lsa yoki eski agent to'xtamasa, launcher tasodifiy `Global\LinorAgentStop-<hex>` nomini oladi va agentga `--stop-event` bilan beradi | bu nomni istalgan foydalanuvchi oldindan egallab, agentni to'xtatib qo'yishi mumkin |
| 1.3.5 | `sc failure` | qo'shimcha `sc failureflag 1` | usiz Windows xato kodi bilan tugagan service'ni qayta ishga tushirmaydi |
| 1.4.9, E.1 | ko'pi bilan 16 ulanish | 16 ga faqat `hello`dan o'tganlar kiradi; `hello`gacha bitta manzildan ko'pi bilan 4 ta | jim turgan ulanishlar o'qituvchini siqib chiqarmasin |
| 1.5.8 | ochishda `SwitchDesktop` | kirish desktopi haqiqatan qaytguncha takrorlanadi | Winlogon ekrani ochiq payt Windows almashtirishni rad etadi |
| 1.4.4 | egalik xatosi | `lesson.renew` dars yo'qligida `not_found` qaytaradi, boshqa buyruqlar `not_owner` | 1.9.7 o'qituvchi dasturi qayta egallashi uchun shu farqqa tayanadi |
| 1.5.4 | — | agent to'xtaganda helper va UI ham yopiladi | aks holda `bin\<versiya>` fayllari band bo'lib qoladi |
| 1.5.9 | `Id`lar `kf-ids.json`dan | Microsoft hujjatidagi nomlar | Stage 0.4 o'tkazilmagan; tizim bilmagan `Id` logga yoziladi |
| 1.5.12 | `logoff` | `delay_s`ni agentning o'zi kutadi | Windows'da kechiktirilgan logoff yo'q |
| 1.5.14 | helper fayl ochmaydi | helper'da log yo'q | point talabi |
| 1.7.4, 1.7.5 | xona ziddiyati o'rnatish qadamida tekshiriladi | hech narsa o'zgarmasdan oldin ham tekshiriladi | xato fayl ishlab turgan agentni to'xtatib qo'ymasin |
| 1.7.5 | — | `previous.txt` faqat versiya o'zgarganda yoziladi; papkalar himoyalangan huquq va Administrators egaligi bilan birdaniga yaratiladi, `state`, `bin` va `bin\<versiya>` ham tekshiriladi | bir xil versiyani qayta o'rnatish oldingi versiyani yo'qotmasin; o'quvchi tekshiruv bilan yozish orasida papka yaratib, SYSTEM huquqini olmasin |
| 1.7.9 | — | noto'g'ri argumentlar 10 kod qaytaradi | `clap`ning 2 kodi "huquq yo'q" bilan to'qnashadi |
| 1.7.10 | — | MSVC uchun `+crt-static` (`.cargo/config.toml`) | o'quvchi kompyuterida Visual C++ runtime bo'lmasligi mumkin |
| F.9, 1.9.14 | `agents` jadvali | qo'shimcha `first_seen_ms` ustuni | 1.9.14 "birinchi ko'ringan vaqt"ni ko'rsatishni talab qiladi |
| 1.8.10 | sozlamalarda ism | ism o'zgarsa, o'z ruxsatnomasi qayta imzolanadi (Boshqaruv paroli so'raladi) | agent egasining ismini ruxsatnomadan oladi |
| 1.8.7 | — | usta tugagach Boshqaruv qulflanadi | keyin o'tirgan odam parolni bilishi kerak |
| 1.8.15 | `cargo tauri build` | `pnpm --filter linor-teacher exec tauri build` | o'sha CLI, versiyasi `pnpm-lock.yaml`da qotirilgan |
| 1.9.2 | topish javobi holatni belgilaydi | tasdiqlangan (`active`) qatorni imzosiz javob faqat xonasi o'zgarganda `pending` qiladi; `removed` qator `pending` bilan qaytadi | soxta datagramma tasdiqni bekor qilmasin; qayta o'rnatilgan kompyuter ko'rinsin |
| 1.9.7 | band kompyuter o'tkazib yuboriladi | begona dars tugasa, kompyuter davom etayotgan darsga qo'shiladi | xona to'liq boshqarilsin |
| 1.9.10 | `targets` `"all"` | faqat shu dars egallagan kompyuterlar | oflayn va band kompyuter xato hisoblanmaydi |
| 1.9.11 | `power` kechikishi ko'rsatilmagan | 30 soniya | o'quvchi ogohlantirishni ko'rib, ishini saqlab ulgursin |
| 1.9.14 | `<prefiks>-01`, `-02` … | xonada band nomlar tashlab ketiladi | ikki kompyuter bir xil nom olmasin |
| 1.9.18 | soxta agent | haqiqiy agent yadrosi (`linor-agent` kutubxonasi) loopback'da | protokolning ikki tomoni birga tekshiriladi |
| 1.10.1 | — | `.github/workflows/windows.yml` | paketlar va testlar haqiqiy Windows'da, MSVC bilan yuradi (loyiha egasi roziligi bilan) |
| Phase 2 | kirish sharti: Phase 1 dars sinovi o'tgan | Phase 2 sinovlardan oldin boshlandi | loyiha egasining qarori (2026-12-23); Phase 1 sinovlari B-3 da ochiq qoladi |
| Phase 3 | kirish sharti: Phase 2 dars sinovi o'tgan; `uwf_ok` = `yes` bo'lmasa faqat 3.1–3.3 | 3.1–3.3 sinovlardan oldin boshlandi; 3.4–3.8 uchun keyingi qatorga qarang | loyiha egasining sinovlarni keyinga qoldirish qarori (2026-12-23) |
| 0.6, Phase 3 | 3.4–3.8 faqat `uwf_ok` = `yes` (3.8 uchun `servicing_ok` = `yes`) bo'lsa | kod sinovdan oldin yoziladi; `uwf_ok`, `servicing_ok`, `registry_commit_ok`, `boot_fix` va `uwfvol_log_name` **o'lchanmagan**, ularga bog'liq qiymatlar taxmin; Stage 0.6 o'tkazilgach qayta ko'riladi, ungacha haqiqiy sinfda muzlatish yoqilmaydi | loyiha egasining UWF sinovini keyinga qoldirish qarori (2026-12-23) |
| F.1 | sakkizta tekshiruv qoidasi | jadvaldagi oraliqlar ham tekshiriladi (`logs.retention_days`, `freeze.maintenance`, `login.auto_logout_min`) va `lesson.may_open_categories` 3-qoida bo'yicha | jadvaldagi tur shuni bildiradi; `apps.launchers.args` satr deb olindi |
| 2.1.6 | `Engine::build(base, layer, relay_host)` | qo'shimcha `Engine::with_categories` | F.4 ning 1, 3 va 5-qadamlari kategoriyalar bo'sh bo'lganda ham sinalsin; mahsulot `build`ni ishlatadi |
| 2.1.7 | faylni odam yuklaydi | `google_domains.txt`ni model yukladi (187 domen) | manzilga ruxsatni loyiha egasi berdi |
| 2.2.5 | `check_admin_signed` `issued_ms` bilan | `check_stored_admin_signed`: `BUILD_TIME_MS` ham hisobga olinmaydi | aks holda agent yangilangach, ruxsatnomasi tugagan yordamchi admin imzolagan siyosat yo'qolib, blok ochilib qolardi |
| E.5 | `policy.get`: data `doc` yoki `null` | `{ "doc": ... }`, qiymati `null` bo'lishi mumkin | `revocations.get` bilan bir xil shakl |
| 2.3.2 | tinglovchilar `127.0.0.1` va `[::1]` | Windows'da IPv6 o'chirilgan bo'lsa, faqat `127.0.0.1` | aks holda bunday kompyuterda siyosat umuman ishlamasdi |
| 2.3.5 | — | TCP so'rov RST bilan yopiladi | aks holda 16 ta manba port `TIME_WAIT`da bir necha daqiqa band qoladi |
| 2.4.1 | `adapters()` faqat joriy DNS'ni qaytaradi | `dhcp_dns`, `static_v4`, `static_v6` ham qo'shildi | asl sozlama DHCP'dan yoki qo'lda ekanini faqat registry'dagi `NameServer` ko'rsatadi |
| 2.4.3 | DNS `127.0.0.1` va `::1` bo'lmasa almashtiriladi | DNS'i umuman yo'q protokol almashtirishni talab qilmaydi | IPv6 o'chirilgan adapterda buyruq har 30 soniyada qayta bajarilardi |
| 2.4.6 | `upstream_dns.json`dagi har adapter | ayni paytda proksiga yo'naltirilgan adapterlar; faylda yozuvi bo'lmasa DHCP | administrator keyin qo'ygan sozlama saqlanadi, fayl buzilsa ham internet tiklanadi |
| 2.4.10 | service to'xtagach vazifa o'chiriladi | service to'xtatilishidan oldin ham o'chiriladi | aks holda `LinorWatchdog` o'rnatish yoki o'chirish o'rtasida service'ni yoqib yuborishi mumkin |
| 2.5.1 | — | asosiy siyosat hali yo'q bo'lsa `guard.lesson.apply` `not_found` (`msg` = `no_policy`) qaytaradi | siyosatsiz DNS proksi ishlamaydi, qatlam "qo'llandi" deyish yolg'on bo'lardi |
| 2.5.4 | — | boshqa o'qituvchining `template_id`si bilan kelgan shablon `forbidden` | aks holda birovning shablonini almashtirib yuborish mumkin bo'lardi |
| 2.6.3 | — | helper uzilsa `status.active` `null` bo'ladi | foydalanuvchi chiqib ketgach eski oyna ko'rinib turmasligi uchun |
| 2.6.7 | `limit` 5000 gacha | sahifa `MAX_JSON_FRAME`ga sig'adigan qatorlarda to'xtaydi; log bo'sh sahifa bilan tugaydi | 5000 ta uzun qator 1 MB dan oshib, ulanishni yopardi |
| 2.7.6 | — | o'zganing qoidalari faqat imzosi, xonasi va `SERIAL_MAX` to'g'ri bo'lsa raqamimizni oshiradi; admin nomi `meta`da `policy_foreign_name_<room_id>`da turadi | imzosiz hujjat raqamni ko'tarib yuborolmaydi; ogohlantirish qayta ishga tushgandan keyin ham qoladi |
| 2.7.6 | — | imzolangan siyosat `MAX_JSON_FRAME`ga sig'masa, nashr `too_large` bilan to'xtaydi | aks holda u tarmoq xatosiga o'xshab, cheksiz qayta yuborilardi |
| 2.7.10 | — | import: jami 5000 dan oshsa yoki fayl 16 MB dan katta bo'lsa, fayl butunlay rad etiladi | ro'yxatning qaysi qismi qolgani noma'lum bo'lmasligi uchun |
| 2.8.2 | `None`, `Inline(Layer)`, `Template(template_id)` | `Template` qoidalarning o'zini ham saqlaydi; qo'llangan shablon tahrirlansa yoki o'chirilsa, dars `Inline` bilan davom etadi | panel qoidalarni ko'rsatishi kerak; o'chirish darsni to'xtatmasligi kerak |
| 2.8.2 | — | qatlam qayta yuboriladi: u o'zgarsa, kompyuterning asosiy siyosati yangilansa, kompyuterda qatlam yo'qolsa yoki qayta ulansa; rad javob faqat shu holatlarda takrorlanadi | dars 8 soatdan oshsa, qatlam yana qo'llanadi; rad etgan kompyuterga cheksiz so'rov ketmaydi |
| 2.8.3 | — | sayt `allow` va `block`dan faqat bittasida turadi, oxirgi tanlov kuchda | aks holda bloklash tugmasi ruxsatni bekor qilmasdi |
| 2.8.4 | — | qatlamni rad etgan kompyuterlar alohida qizil xabarda sanaladi | `layer.partial` faqat qisman qo'llangan holat uchun |
| 2.8.5 | — | mavjud nom bilan saqlash o'sha shablonni almashtiradi; nom 40 belgigacha | bir xil nomli shablonlarni ajratib bo'lmaydi |
| 2.8.6 | `template.delete` onlayn kompyuterlarga | oflayn kompyuterdagi nusxa unga keyingi shablon yuborilganda o'chadi | u faqat egasiga ko'rinadi va o'zi kuchga kirmaydi |
| 2.8.10 | — | xona doim tanlangan; so'rov sahifa ochilganda, xona almashganda, "Ko'rsatish" bosilganda va sahifalashda yuboriladi | har so'rov bitta `audit` qatori, har harf uchun emas |
| 3.1.2 | odam `RELEASE_PK`ni yozadi | kalit hali yaratilmagan: `RELEASE_PK` bo'sh va agent har qanday paketni rad etadi (B-4) | maxfiy kalit faqat dastur egasida bo'lishi kerak |
| 3.1.4 | `verify_package(…, launcher_version)` | launcher versiyasi ham `Option` | o'qituvchi paketni ko'rayotganda kompyuter hali tanlanmagan |
| 3.1.4 | 3-shart: imzo | versiya matni ham shu shartda tekshiriladi | u papka nomiga aylanadi |
| 3.2.2 | — | bir vaqtda bitta yuklash (`busy`); dars tugashini kutayotgan paket qayta yuborilsa, darhol qabul qilingan deb javob beriladi | ikki admin bir faylga yozmaydi; ilova qayta ochilganda ortiqcha yuklash bo'lmaydi |
| 3.2.5 | `result` = `ok` | launcher qaytargan bo'lsa `rolled_back` | aks holda qaytarish jurnalda muvaffaqiyatli yangilanishga o'xshardi |
| 3.2.6 | 0 va 75 dan boshqa kod | umuman ishga tushmagan agent erta nosozlik hisoblanmaydi | 2.9 dagi fayl nomini o'zgartirish sinovi versiyani qaytarmasligi kerak |
| 3.2.9 | — | `package-update --crash-on-start` | sinov paketini yig'adigan buyruq kerak |
| 3.3.4 | "Hammasiga" sinovdan keyin yoqiladi | shart backend'da ham tekshiriladi: bittadan ko'p kompyuterga yuborish va avto-tarqatishni yoqish uchun; sinov natijasi xotirada, ilova qayta ochilsa 2 daqiqa qayta kutiladi | faqat tugmani o'chirish sinovni chetlab o'tishga yo'l qo'yardi |
| 3.3.5 | — | boshqa paket yuklansa avto-tarqatish o'chadi | yangi paket ham avval bitta kompyuterda sinaladi |
| 3.3.5 | — | avto-tarqatish: aloqa xatosi va `busy` keyingi 30 s siklda, disk kabi xatolar 10 daqiqadan keyin, F.8 shartlari buzilsa qayta urinilmaydi | javob o'zgarmaydigan joyda tarmoq band qilinmaydi |
| 3.3.6 | qaytarilgan paket | `meta.update_rolled_back`da versiya va kompyuterlar saqlanadi; boshqa versiya yuklanguncha "Hammasiga" va avto-tarqatish yopiq | ilova qayta ochilganda nosoz paket tarqalib ketmaydi |
| 3.3 | "Dars tugashini kutmoqda" | paket qabul qilingach yangi versiya ko'ringuncha shu holat; o'chib-yongan va eski versiyada qolgan kompyuter yana "Eskirgan" | agent javobi darhol almashish bilan kutishni ajratmaydi; kutayotgan paket faqat agent xotirasida |
| 3.3 | — | `audit`da har kompyuterga bitta `update_push` (paket qabul qilinganda) | takroriy urinishlar jurnalni to'ldirmasin |
| 3.4.2 | xususiyat nomlari `docs/spikes/uwf-cim.json`dan; namunalar `linor-win/tests/fixtures/`da | nomlar Microsoft hujjatidagi `UWF_*` sinflaridan; namuna `linor-core::freeze` testida | Stage 0.6 o'tkazilmagan (B-5); shu testlar Linux'da ham ishlaydi |
| 3.4.3–4 | alohida funksiyalar va `Uwf` trait'i | bitta `UwfCmd` turi; `Platform` trait'ining `uwf_status` va `uwf` funksiyalari | agentda OS chaqiruvlari bitta trait ortida; testda chaqiruvlar ketma-ketligi ko'rinadi |
| 3.5.1 | istisno qo'shish | takror qo'shish xato qaytarsa, `get-exclusions` ro'yxatidan tekshiriladi; `DATA_DIR` va `C:\LinorData` istisnosi bo'lmasa muzlatish yoqilmaydi, Defender istisnosi xatosi faqat logga yoziladi | istisnosiz agent holati va o'quvchi ishlari har yuklashda yo'qoladi; Defender o'rnida boshqa antivirus bo'lishi mumkin |
| 3.5.1 | yorliqni `WScript.Shell` yaratadi | `DATA_DIR\tmp`da lotin nom bilan yaratilib, keyin ko'chiriladi | `WScript.Shell` tizim kod sahifasida yo'q harfli nomni yoza olmaydi |
| 3.5.5 | holat o'qilgach hisoblanadi | UWF holati o'qilmasa yuklash hisoblanmaydi va 30 soniyadan keyin qayta uriniladi | xato bitta eritilgan yuklashni yo'qotmasin |
| 3.6.4 | 120 soniyalik sanoq | xabar matnida soniya soni bor, jonli sanoq yo'q | `power` xabari ham shunday ishlaydi (1.6) |
| 3.6 | hodisa daraja o'zgarganda yuboriladi | kuchda qolgan ogohlantirishlar `events.sub` ochilganda ham yuboriladi | aks holda ilova qayta ochilsa kartochkadagi belgi yo'qoladi |
| 3.7.2 | "Qayta yuklash" | mavjud `power` buyrug'i bilan, faqat shu xonada o'z darsi ochiq o'qituvchida ishlaydi; aks holda tugma o'chiq va sababi yozilgan | E.5 da darssiz qayta yuklash buyrug'i yo'q |
| 3.7.3 | "birinchi muzlatishdan oldin" | har kompyuter uchun alohida: shu ilovada hali muzlatilmagan kompyuter bo'lsa ro'yxat chiqadi | bitta sinov kompyuteri butun xona uchun ro'yxatni o'chirib qo'ymasin |
| 3.7.5–6 | belgi | kompyuter qayta yuklanganda, eritilganda yoki `freeze.get` chegaradan past qiymat ko'rsatganda yo'qoladi | agent pasayish haqida hodisa yubormaydi |
| 3.8.3–5 | dars xizmat sessiyasida rad etiladi | so'rov qabul qilingan paytdan boshlab | qayta yuklanishgacha qolgan 60 soniyada dars boshlanmasin |
| 3.8.5 | `lesson.claim` → `busy` | bunday kompyuter xonadagi darsni to'xtatmaydi: qolganlarida dars boshlanadi, u tayyor bo'lgach o'zi qo'shiladi | yangilanish soatlab davom etishi mumkin |
| 0.5, 0.8 | `screen_view_max_fps`, `channel_mode` o'lchov bilan | `consts.rs`da `SCREEN_VIEW_MAX_FPS` = 5 (ikki qiymatdan kichigi), `CHANNEL_BASE64` = `false`; o'lchanmagan | sinovlar keyinga qoldirilgan (B-1); base64 yo'li ham yozilgan |
| Phase 4 kirish sharti | Phase 3 dars sinovi o'tgan | foydalanuvchi qarori bilan sinovdan oldin boshlandi | sinovlar keyinga qoldirilgan (B-3, B-5) |
| 4.1.1 | `Frame` `linor-win`da | `linor-core::screen::Frame` | C.2: `linor-win` va `linor-net` bir-biriga bog'lanmaydi |
| 4.1, 4.4.1 | ko'rish alohida oqimda | kichik rasm va ko'rish bitta "camera" oqimida | bitta GDI resurslari to'plami; oqim pipe'ni kutsa kadr olinmaydi |
| 4.3.3 | o'zgarmagan kadr yuborilmaydi | faqat kursor siljigan bo'lsa, uning ostidagi bitta plitka yuboriladi | aks holda 4.4 "Tekshiruv"dagi sichqoncha harakati ko'rinmaydi; E.6.4 plitkasiz kadrni taqiqlaydi |
| 4.4.2, 4.5.4–5 | kadrlar oqimdan oqimga yoziladi, `DemoCache` | agent va UI'da `TileStore` + har qabul qiluvchiga `TileSender` | sekin tarmoq yoki UI pipe'ni to'xtatmaydi; UI qayta ulansa to'liq kadr shu yerdan chiqadi |
| 4.5.7 | 30 soniya jimlikda UI oynani yopadi | agent ham shu muddatda namoyishni to'xtatadi | klaviatura cheklovini faqat agent oladi |
| 4.2.2 | `frame`, `same`, `nouser` | rasm olib bo'lmasa (masalan `Ctrl+Alt+Del`) hodisa yuborilmaydi | kartochka 10 soniyadan keyin o'zi xiralashadi, eski rasm yangi bo'lib ko'rinmaydi |
| Phase 5 kirish sharti | Phase 4 dars sinovi o'tgan | foydalanuvchi qarori bilan sinovdan oldin boshlandi | B-3 |
| 5.1.3 | `zip` | arxivni `extension/scripts/zip.mjs` yozadi | B.7 da JavaScript zip kutubxonasi yo'q |
| 5.1.3 | manifest `key` | ochiq kalit; uning maxfiy yarmi saqlanmagan | identifikator uchun ochiq kalit yetadi, dev yig'ma imzolanmaydi |
| 5.3.3 | `...<domen>/<yo'l>...` | domendan keyin ixtiyoriy `.` va `:port` | aks holda `youtube.com./shorts` qoidani chetlab o'tardi; ASCII bo'lmagan yo'l foizli yozuvga o'tkaziladi |
| 5.3.2 | hamma yo'l qoidasi qo'shiladi | brauzer qabul qilmagan naqsh tashlab ketiladi (sahifa baribir `check` bilan ushlanadi) | bitta yaroqsiz naqsh butun almashtirishni bekor qiladi |
| 5.3.6 | tugma har doim `blocked.requested`ga almashadi | agent bilan aloqa bo'lmasa `blocked.offline` chiqadi | yuborilmagan so'rov yuborildi deb ko'rsatilmaydi |
| 4.4.7 | `view.limit` | `error.view_limit` | hamma buyruq xatosi `error.<kod>` kalitidan olinadi |
| 4.5.3 | 10 soniya ketma-ket yarmidan kam | oxirgi 10 soniyaning o'rtachasi yarmidan kam | har 10 soniyadagi to'liq kadr darajaning qaytishiga to'sqinlik qilardi |
| 4.5.3 | — | 4-darajada ham chegara oshsa, rasmlar o'rtacha sig'guncha, ko'pi bilan 9 soniya to'xtaydi | o'quvchi oynasi 30 soniya jimlikda yopiladi |
| 4.5.8 | — | birinchi kadr ekran ochilishidan oldin olinadi; olinmasa qulf qoladi (`demo_screen`) | namoyish boshlanmasa ekranlar ochilib qolmaydi |
| 4.2.8 | — | karta 10 soniya xabar kelmasa xiralashadi; `nouser` eski rasmni o'chiradi | eski rasm joriydek ko'rinmaydi |
| 4.4.5 | — | dars tugasa ko'rish oynasi ochiq qoladi, rasm o'rnida xabar va "Qayta ulanish" chiqadi | A.5: darssiz ekran ko'rsatilmaydi |
| 5.2.1 | faqat `serde_json` va `linor-win` | `linor-core` ham (konstantalar) | `linor-win` uni baribir olib keladi; nomlar ikki joyda yozilmaydi |
| 5.2.3 | ota jarayon | ota jarayon `cmd.exe` bo'lsa, uning otasi | Chrome'ning ba'zi versiyalari hostni `cmd.exe` orqali ishga tushiradi |
| 5.2.9 | `decide(host)` | `localhost`, `127.*`, `[::1]` va mahalliy nomlar (`.lan` va h.k.) tekshirilmaydi | DNS ham ularni siyosatsiz o'tkazadi; dasturlash darsida mahalliy server ochiladi |
| 5.2.10 | — | bitta brauzerdan 30 soniyada 200 tagacha turli sahifa, hamma brauzerdan 60 soniyada 30 tagacha turli host so'rovi; `logs.titles` `false` bo'lsa sarlavha yozilmaydi | pipe'dan ishonchsiz ma'lumot keladi, u jurnalni to'ldirib yuborolmasligi kerak |
| 5.4.3 | — | `games.txt`da `chess.com` va `lichess.org` yo'q; `ai.txt`da `character.ai` kabi suhbat ilovalari bor | shaxmat maktabda foydali; ro'yxatni odam ko'rib chiqadi |
| 5.4.5 | fayl yo'q bo'lsa kategoriya bo'sh | buzilgan fayl ham bo'sh hisoblanadi, fayl ochilganda `fst` nazorat yig'indisi tekshiriladi | buzilgan fayl dvigatelni to'xtatmasligi kerak |
| 5.5.3 | uch qiymat yoziladi | identifikator bo'sh bo'lsa (B-6) hech biri yozilmaydi | faqat `*` yozilsa, Linor Guard ham taqiqlanib qolardi |
| 5.5.6 | ro'yxatdagi nomlar o'chiriladi | faqat qiymati Linor yozishi mumkin bo'lganlardan biriga teng bo'lsa o'chiriladi | boshqa administrator yozgan `ExtensionInstallForcelist\\1` saqlanib qoladi |
| 5.6.1 | odam o'lchaydi | `scripts/windows-measure.ps1` GitHub'ning Windows Server mashinasida ham o'lchaydi | 4–7-pointlar shu natijaga bog'liq; sinf kompyuteridagi o'lchov baribir kerak (B-1) |
| 5.6.2 | — | jarayon yopilishidan oldin uning fayl nomi yana tekshiriladi | PID boshqa dasturga o'tib qolishi mumkin |
| 5.7.1 | `Linor Block DoT` bitta qoida | `Linor Block DoT TCP` va `Linor Block DoT UDP` (DNS uchun ham shunday) | bitta firewall qoidasi bitta protokol uchun bo'ladi |
| 5.8.1 | filtrlar: xona, sana, kompyuter | sana uchun tayyor davrlar (bugun, 7 kun, 30 kun) ham bor; bir vaqtda bitta hisobot ko'rsatiladi | har ko'rish `audit`ga bitta aniq qator bo'lib yoziladi |
| 5.8.2 | dars xulosasi | saytlar va bloklar faqat shu darsda qatnashgan kompyuterlardan olinadi; tugashi yozilmagan darsda ular hisoblanmaydi | qatnashmagan kompyuter va noma'lum davr sonlarni buzadi |
| 5.8.8 | olti buyruq | yana `report_pcs` (faqat kompyuter nomlari) | filtr ro'yxati uchun jurnalni so'rash ortiqcha `audit` qatori yozardi |
| Phase 6 kirish sharti, 6.1.6 | Phase 5 sinovi va `relay_ok` | foydalanuvchi qarori bilan ulardan oldin boshlandi | B-3, B-7 |
| 6.1.3 | dastur hujjatdagi usulda o'rnatiladi | rasmiy tayyor dastur, SHA-256 yig'indisi `install.sh`da yozilgan | 1 GB xotirali serverda manbadan yig'ib bo'lmaydi |
| 6.1.5 | `spikes/relay-check` alohida endpoint quradi | `linor-net::build_net_endpoint`ni ishlatadi | mahsulotdagi sozlamaning o'zi sinaladi |
| 6.2.3 | `relay_url` bor bo'lsa `Linor Net` qoidasi | yo'q bo'lsa qoida o'chiriladi | keraksiz ochiq port qolmasin |
| 6.2.4 | — | rele manzili `https://<domen>[:port]` bo'lishi shart (`http` faqat `localhost` uchun) | xato manzil bilan imzolangan hujjat internet yo'lini jimgina o'chirib qo'ymasin |
| E.1.6 | 16 ta ulanish | chegara `ep_lan` va `ep_net` uchun umumiy | ikkinchi yo'l chegarani ikki baravar qilmasin |
| 6.6.2 | bitta tarqatuvchi | yangisi eskisining o'rnini oladi | tarqatuvchi o'chib qolsa, eski ulanish yana bir necha soniya ochiq ko'rinadi |
| 6.6.4 | buyruqlar qayta uzatiladi | har kompyuter uchun alohida vazifa tarqatuvchining o'zidagi namoyishni takrorlaydi; uzilgan kompyuterga 3 soniyadan keyin qayta ulanadi | kech ulangan yoki sekin kompyuter to'liq kadrni o'zi oladi |
| 6.6.2–4, 6.7.2 | ovoz tarqatuvchi orqali ham boradi | har kompyuterga o'qituvchidan to'g'ridan-to'g'ri, internetda ham | bitta oqim ~30 kbit/s; tarqatuvchi faqat kechikish va uzilish joyini qo'shardi |
| 6.2.5 | xona uchun rele manzili | manzil hamma xonaga bitta; saqlanganda internet yoqilgan xonalarning hujjatlari qayta imzolanadi | xonalarda turli rele kerak emas; o'qituvchining `ep_net`i ham bitta relega ulanadi |
| 6.2.5 | "Tekshirish" tugmasi | vaqtinchalik kalit bilan ulanadi, chegarasi 10 soniya | asosiy kalit bilan ikkinchi ulanish ishlab turgan dars ulanishini uzib qo'yishi mumkin |
| 6.2.6 | `room.put` har 30 soniyada | rad etgan kompyuterga (eski agent) faqat uning versiyasi yoki hujjat o'zgarganda qayta yuboriladi | behuda takror va log to'lib ketmasin |
| 6.3.2 | avval LAN, keyin internet | LAN birinchi marta 6 soniya kutiladi; uzilgan LAN yana bir marta sinaladi, keyin darhol internet | topish javobi kelguncha ortiqcha internet ulanishi ochilmasin |
| 6.3.7 | internetda faqat andozalar | xonada bitta kompyuter ham internet orqali bo'lsa, qo'lda kiritish butun xona uchun o'chadi; "Tozalash" va olib tashlash (andoza) ishlaydi | xonada ikki xil qoida qolmasin |
| 6.3.7 | admin buyruqlari | siyosat va muzlatish varag'ida internetdagi kompyuter `lan_only` xatosi bilan ko'rinadi | odam nega o'zgarmaganini ko'rsin |
| 6.5.2 | faqat ko'rinayotgan kartochkalar | ko'rinmayotgan kartochka oxirgi rasmini saqlaydi | qaytganda bo'sh joy chiqmasin |
| 6.5.4 | internet tezligi chegarasi | namoyishga ham amal qiladi (kamida bitta kompyuter internet orqali bo'lsa) | umumiy yuklash kanali bitta |
| 6.6.6 | tarqatuvchi | to'g'ridan-to'g'ri ochilgan oqim shunday qoladi, kech ulangan kompyuter ham to'g'ridan-to'g'ri oqim oladi; tarqatuvchi LAN'ga o'tsa, oqimlar qayta taqsimlanadi | ishlab turgan oqimni ko'chirish tasvirni uzadi |
| 6.4.4 | bekor qilish oynasi | `docs/SECURITY.md`da "keyin" deb yozilgan | oyna Stage 8.2 da qo'shiladi |
| 6.7 | faqat `webcodecs_audio_ok` = `yes` bo'lsa | shart Edge 159 da (WebView2 bilan bir xil dvigatel) skript bilan o'lchandi: Opus kodlash va ochish ishladi (2026-12-24); Tauri oynasida odam sinamagan (B-1) | VM sinovisiz ham kodni yozish mumkin bo'ldi, eshitib ko'rish odamga qoladi |
| 6.7.1 | mikrofon oqimi to'g'ridan-to'g'ri kodlanadi | oldin 48000 Hz, 1 kanalga keltiriladi | boshqa chastotali yoki stereo mikrofonda kodlovchi xato berardi |
| 6.7.3 | UI pipe'ida bo'lak formati yozilmagan | `audio.chunk` xabari, undan keyin bitta ikkilik freym (`file.chunk` kabi) | pipe'da boshqa ikkilik freymlar ham bor |
| 6.7.3 | ovoz `audio.stop` yoki dars tugashi bilan to'xtaydi | 30 soniya bo'lak kelmasa ham to'xtaydi; 4000 baytdan katta bo'lak rad etiladi | o'qituvchi yo'qolsa, oyna ochiq qolmasin |
| 6.7.4 | `tauri.conf.json`da autoplay parametri | yozilmadi: Tauri (`wry`) uni o'zi beradi | takror sozlama kerak emas |
| 6.7.5 | `DesiredState.audio: bool` | ovozning `audio_id` raqami (`Option<Uuid>`) | kechikkan `audio.stop` yangi ovozni o'chirmasin |
| 7.1.2–7.1.4 | nom chegaralari yozilmagan | ism 80, sinf 20 belgigacha; zaxira eskirgani belgisi yoqilmaydi | bo'sh yoki juda uzun nom kirmasin; zaxiraga o'quvchilar faqat 8.7 da qo'shiladi |
| 7.1.7 | `roster.put` natijasi yozilmagan | `policy.put`dagi kabi `serial` | ikkala hujjatning serial qoidasi bir xil (D.8) |
| 7.2.1 | sichqoncha bilan suriladi | strelka tugmalari bilan ham; joyi saqlanmagan kartochkalar 5 tadan qatorga teriladi | sichqonchasiz foydalanish; birinchi ochilganda bo'sh ko'rinmasin |
| 7.2.2 | joylashtirish kimga ochiqligi aytilmagan | Boshqaruv paroli so'ralmaydi; faol o'quvchilarning ismi va sinfi xona sahifasida ko'rinadi (PIN haqida ma'lumot yo'q); joy bitta sinf va bitta xona ichida bitta o'quvchiga bitta | sinfni o'qituvchi joylashtiradi; ro'yxatni tahrirlash va nashr qilish admin ishi bo'lib qoladi |
| 7.2.3 | belgi `seats` o'zgarganda chiqadi | o'quvchilar yoki PIN o'zgarganda ham chiqadi | ular ham shu hujjatda; aks holda admin yangi o'quvchi kompyuterlarga yetmaganini bilmay qoladi |
| 7.2.4 | dars boshlash oynasiga "Sinf" tanlovi qo'shiladi | bunday oyna yo'q edi: faol o'quvchi bo'lsa kichik oyna ochiladi, bo'lmasa dars avvalgidek darhol boshlanadi | ro'yxat yuritmaydigan xonada ortiqcha bosish bo'lmasin |
| 7.3.2 | `login.try` xatosi: `wrong_pin` yoki `locked` | yana `closed` (oyna ochiq emas) va `unknown_student` (ro'yxat almashgan) | UI ularni "Kirib bo'lmadi" deb ko'rsatadi |
| 7.3.3 | PIN'i yo'q o'quvchi haqida aytilmagan (`has_pin` yuboriladi) | u PIN so'ralmasdan kiradi; ro'yxatda o'quvchi bo'lmasa kirish oynasi chiqmaydi | aks holda kompyuterni hech kim ocha olmaydi |
| 7.3.4 | "Yo'q" javobidan keyin `login.show` | `pin` rejimida va `seat` rejimida dars ketayotganda; `off` rejimida oyna chiqmaydi. O'quvchi faqat "Ha" dan (yoki 30 soniyadan) keyin kirgan hisoblanadi | rejim o'chiq yoki dars yo'q paytda kompyuter yopilib qolmasin; jurnalga noto'g'ri ism tushmasin |
| 7.3.7 | `login.state` UI `ready` yuborganda `resend_ui_state()` ichida yuboriladi | `ui_ready()` ichida `login_ready()` yuboradi | `resend_ui_state()` nom yoki til o'zgarganda ham ishlaydi, kirish oynasi yopilib-ochilib ketardi; `Mening papkam` nomli oddiy papka bo'lsa "Mening papkam (2)" deb nomlanadi, o'chirilmaydi |
| 7.4.4 | buzilgan uzatishda agent `internal` qaytaradi; `done` maydonsiz | javob hali ketmagan bo'lsa `internal`; ketgan bo'lsa oqim `done`siz tugaydi va o'qituvchi ilovasi uni `internal` deb ko'rsatadi. `done`da `skipped` (kompyuterda qolgan fayllar soni) bor; UI e'lon qilganidan ko'p bayt yuborsa pipe ulanishi yopiladi | E.3 da oqim o'rtasidagi xato shakli yo'q; o'qituvchi ish chala kelganini bilishi kerak |
| 7.4.7 | bir kunda qayta yig'ish haqida aytilmagan | bor fayl almashtirilmaydi: mazmuni bir xil bo'lsa qayta yozilmaydi, boshqacha bo'lsa ` (2)` qo'shiladi; bir ismli ikki o'quvchining papkasiga kompyuter nomi qo'shiladi; Hujjatlar papkasini Windows aytadi (ko'chirilgan bo'lishi mumkin) | o'quvchining avvalgi ishi yoki boshqa sinfning ishi yo'qolmasin |
| 7.5.4 | dars tugaganda ovoz haqida aytilmagan | dars tugasa, boshqa dars boshlansa yoki agent 30 soniya yo'qolsa ovoz qaytadi; `sound.mute` helper ulanganda ham yuboriladi | qulf bilan bir xil qoida: uzilgan dars jim kompyuter qoldirmasin. SYSTEM nomidan `SetMute` ishlashi hali haqiqiy xizmatda tekshirilmagan |
| 7.6.4 | Test savollarni ketma-ket so'rovnoma qilib yuboradi. | Hamma javob bergan bo'lsa, keyingi savol vaqt tugashini kutmaydi; o'qituvchi "Keyingi savol" bilan ham o'tkaza oladi. Test fayli dasturning o'zida tuziladi va saqlanadi. | Savollar orasida bo'sh kutish bo'lmaydi; o'qituvchi JSON faylni qo'lda yozishi shart emas. |
| 7.7.2 | `attendance` jadvalida faqat qatnashganlar | `lessons`ga `class`, `attendance`ga `present` ustuni qo'shildi | oyna dars tugagandan keyin ham sinfni bilishi va o'qituvchi qo'ygan "yo'q" belgisi avtomatik yozuvdan ustun turishi kerak |
| 7.7.3 | `hand` faqat ui → agent | agent joriy holatni `hand` bilan UI'ga ham qaytaradi va yangi `events.sub` oqimi boshida yuboradi | dars tugaganda, agent yoki UI qayta ishga tushganda tray belgisi haqiqiy holatdan farq qilmasin |
| 7.8.4 | ilova har 3 soniyada `move` yuboradi | `dy = 0` bo'lgan `wheel` yuboradi | takror `move` birgalikda boshqarishda sichqonchani o'quvchidan tortib oladi |
| 7.9.2 | imtihon shabloni internet orqali `template_id` bilan yoqiladi | imtihon oynasidagi sozlama saqlangan andoza bilan bir xil bo'lsa, ilova uni o'zi `template_id` bilan yuboradi; ruxsat etilgan dasturlar va ovoz belgisi andozaga kirmaydi | `Layer`da bu ikki maydon yo'q, tanlash uchun alohida tugma ham kerak emas |
| 7.9.2 | `duration_ms` = tanlangan davomiylik | kompyuter qayta ulanganda faqat qolgan vaqt yuboriladi | aks holda qayta ulangan kompyuterda cheklov imtihondan uzoqroq qoladi |
| 8.1.3 | jadvalda har ruxsatnoma alohida qator | har o'qituvchiga bitta qator: eng yangi ruxsatnomasi | uzaytirilgan ruxsatnomaning eskisi ham ko'rinsa, qaysi biri amalda ekani chalkashadi |
| 8.2.1 | tugma bitta ruxsatnomani bekor qiladi | o'qituvchining hamma amaldagi ruxsatnomalari birga bekor bo'ladi | uzaytirishdan keyin eskisi ham amalda qoladi, jadvalda esa faqat yangisi ko'rinadi |
| 8.4.6 | `install --pair` kodni so'raydi | kod o'rnatish tugagach so'raladi; ulanib bo'lmasa dasturlar o'rnatilgan holda qoladi, chiqish kodi 7, keyin `pair` bilan takrorlanadi | so'rovda `agent_pk` kerak, kalitni esa birinchi ishga tushgan agent yaratadi |
| 8.5.1 | `agent.unpair` hamma fayllarni o'zi o'chiradi va DNS'ni tiklaydi | darhol `membership.json` va `room.json` o'chiriladi, qolgani va DNS — agent qayta ishga tushganda, fayllar o'qilishidan oldin | ishlab turgan vazifalar o'chirilgan faylni qayta yozib qo'yishi mumkin; xona va tasdiq yo'q bo'lsa tozalash har ishga tushishda takrorlanadi, shuning uchun uzilib qolmaydi |
| 8.5.4 | `prepare-image` ro'yxatdagi fayllarni o'chiradi | qo'shimcha: DNS sozlamasi tiklanadi va `upstream_dns.json` o'chiriladi | siyosatsiz agent DNS proksini yuritmaydi, tarmoq kartalari esa boshqa kompyuterda boshqacha |
| 8.6.2 | `LINOR_SIGN_CERT` — sertifikat | sertifikatning Windows omboridagi SHA-1 izi (40 belgi), fayl emas | fayl parolni buyruq qatorida ochiq ko'rsatishni talab qilardi, yangi sertifikatlar esa ko'chirib bo'lmaydigan kalit bilan beriladi |
| 8.6.6 | `diag` zip fayl yaratadi | yo'l berilmasa `C:\ProgramData\Linor\linor-diag.zip` | administrator nomidan ochilgan oynaning joriy papkasi `System32` bo'ladi |
| 8.7.1 | zaxirada `templates` | andozaning nomi va qoidalari saqlanadi, imzosi emas: tiklashda ular yangi ilovaning kaliti bilan qayta imzolanadi | eski ilovaning ruxsatnomasi bekor qilinsa, u imzolagan andozalarni kompyuterlar rad etadi |
| 8.8.1 | qoidalar jadvali va `{{...}}` ichidagi nomlar | fayl nomi, manzil, yo'l va `--parametr` ham lotincha qoladi; saqlangan so'zga qo'shimcha chiziqcha bilan ulanadi (`PIN-лар`) | bular buyruq va manzil, kirillchada ishlamaydi |
| 8.8.4 | `kaa` tarjimasi yo'q bo'lsa til tanlovidan olinadi | `kaa` tanlovda ko'rinmaydi, `kaa.json`da o'zbekcha lotin matni turadi; ilgari tanlangan bo'lsa o'sha joyda ko'rinadi | tarjimon hali yo'q (B-9); bazadagi eski qiymat buzilmaydi |
| 8.8.5 | o'quvchi tili asosiy siyosatdagi `lang`dan | siyosat sahifasining "Qo'shimcha" bo'limiga til tanlovi qo'shildi | ilgari bu maydonni ilovadan o'zgartirib bo'lmasdi |
| 8.9.5 | `cargo metadata` asosida `THIRD_PARTY.md` | JavaScript qismlari ham bor (`pnpm licenses`); nomi, versiyasi, litsenziya turi va manzili yoziladi, to'liq litsenziya matni yozilmaydi | ilovalarda ikkalasi ham ishlatiladi; to'liq matnlar kerakligini yurist aytsa, buyruqqa qo'shiladi |
| 8.10.1 | versiya `1.0.0-rc.1` | `0.9.1` (birinchi nomzod); keyingi nomzodlar `0.9.2`, `0.9.3`, yakuniysi `1.0.0` | C.5 dagi versiya faqat uchta sondan iborat; yangilash tartibi va nosoz versiyadan qaytish shunga tayanadi |
| 5.4.3 | ro'yxatlar tayyor `.fst` fayl bo'lib keladi | ilova ochilganda matndan xotirada yig'iladi | alohida yig'ish qadami kerak emas |
| 5.4.6 | `doh` yangi xonada `hard` | tashkilot zaxiradan tiklanganda ham; bazada bor qoralamalar o'zgarmaydi | tiklangan xonaning o'z qoralamasi yo'q |
| 5.4.6 | "o'qituvchi ocha oladi" | faqat `block` darajasida belgilanadi | F.4 bo'yicha dars faqat `block` kategoriyani ocha oladi |
| 5.4.7 | nomni admin beradi | tayyor ro'yxat nomi rad etiladi; o'z ro'yxati shu nom bilan almashtiriladi; o'chirish yo'q; fayl 64 MiB gacha | tayyor ro'yxatni almashtirish hamma xona siyosatini o'zgartirardi |
| 5.4.7 | `lists.sources_hint` | StevenBlack hosts, OISD, HaGeZi nomlangan | rejada manba yozilmagan; odam tasdiqlashi kerak |
| 5.4.8 | yuborilgan xeshlar | kompyuter tasdiqlansa yoki boshqa xonaga o'tsa unutiladi; bir vaqtda ko'pi bilan 4 ta kompyuterga yuboriladi | qayta o'rnatilgan kompyuterda fayllar yo'q |
| 5.5.7 | `force_extension` | do'kon identifikatorlari bo'sh ekan, yoqib bo'lmaydi | B-6 |
| 5.6.9 | AppLocker rejimi | `APPLOCKER_OK` `false` ekan, tanlab bo'lmaydi va sababi yozilgan; agent ham AppLocker'ga tegmaydi | kod yozilgan, Windows 11'da sinalmagan (B-1) |
| 5.6.6 | `off` rejimida ham XML qo'llanadi | faqat Linor qo'ygan qoida olib tashlanadi, boshqa qoidaga tegilmaydi; `uninstall` ham shunday qiladi | maktabning o'z AppLocker qoidasi o'chib ketmasin |
| 5.6.7 | `enforce`dan keyin 60 soniya ichida UI 3 marta ishga tushmasa | muddat yo'q; faqat AppLocker to'xtatgan (1260-xato) ishga tushirishlar sanaladi; yangi siyosat kelguncha `audit` | o'quvchi kechroq kirishi mumkin; UI'ni o'zi yopib, himoyani o'chira olmasin |
| 5.6.8, 5.6.10 | hodisalar | agent birinchi o'qishda jurnal oxirini belgilaydi, eskilari yozilmaydi; PowerShell'ning `__PSScriptPolicyTest_` fayllari tashlab ketiladi | takror va keraksiz qatorlar bo'lmasin |
| E.5 | kirish so'rovlari | faqat o'z darsida; bitta kompyuterdan 10 tagacha; sayt ochilsa qator yo'qoladi | bitta kompyuter boshqalarnikini siqib chiqarmasin |
| 1.9.2, E.2 | topish javobi imzosiz, undagi `active` holatiga ishoniladi | javob kompyuter kaliti bilan imzolanadi; `active` faqat `hello`dagi imzolangan tasdiq hujjati bilan qabul qilinadi; ro'yxat (ism va PIN xeshlari) faqat shunday isbotlangan kompyuterga boradi | audit V09S-01: tarmoqdagi begona qurilma o'zini tasdiqlangan deb ko'rsatib, o'quvchilar ro'yxatini olishi mumkin edi. 0.9.1 va undan eski agent imzosiz javob beradi, uni yangi ilova ko'rmaydi: o'rnatuvchi bilan yangilanadi |
| 2.7.7, 7.1.6 | rad etgan kompyuterga hujjat qayta yuborilmaydi | faqat o'zgarmaydigan sabablar (`conflict`, `forbidden`, `serial_jump` va hokazo) shunday; boshqa xatodan keyin 60 soniyada qayta yuboriladi | vaqtinchalik xato (masalan to'lgan disk) kompyuterni eski qoidada qoldirmasin |
| D.3 | admin imzosi: ruxsatnoma hozir amalda | ruxsatnoma hujjat imzolangan vaqtda ham amalda bo'lishi va shu xonani o'z ichiga olishi kerak; aks holda `clock` yoki `room_denied` | soati noto'g'ri admin imzolagan hujjat qabul qilinib, qayta ishga tushganda rad etilardi |
| 3.4–3.8 | muzlatish | kodda o'chirilgan (`UWF_OK` = `false`): ilova ham, agent ham muzlatishni rad etadi, eritish ishlaydi | sinovdan o'tmagan (B-5); sinovdan keyin bitta qiymat o'zgartiriladi |
| 1.9.6, 8.3.1 | bitta band kompyuter darsni to'xtatadi | "Bo'sh kompyuterlar bilan boshlash" tugmasi bor; majburiy egallashda rozi bo'lmagan kompyuter chetda qoladi; dars faqat hamma kompyuter chiqqanda tugaydi | bitta buzuq yoki soxta kompyuter butun xona darsini to'xtata olmasin (audit V10S-01, V10S-02) |
| A.5 | loglar 14 kun turadi | bir kunlik fayl 20 MB dan oshsa, qolgan qatorlar yozilmaydi; boshqa kompyuterdan kelgan matn 200 belgiga qisqartiriladi | log diskni to'ldirib qo'ymasin (audit V05S-01) |
| 1.5.8 | `LinorLock` desktopi, 250 ms li tiklash | nom har qulfda tasodifiy (`LinorLock-<32 belgi>`), tiklash 20 ms da; qulf paytida klaviatura va sichqoncha `BlockInput` bilan bloklanadi; helper qulf haqiqatan ko'rinayotganini agentga aytadi | o'quvchi shu nomli desktopni oldindan yaratishi yoki dastur bilan `Default`ga qaytarib turishi mumkin edi (audit V04S-01, V04S-02) |
| E.3 | `status`da nosozlik haqida maydon yo'q | `problems`: `lock`, `helper`, `dns_closed`, `dns_adapter`, `db`; kartochkada qizil matn | himoya ishlamayotganda ham kartochka sog'lom ko'rinardi (H10-01) |
| 1.5.6 | agent to'xtaganda helper darhol yopiladi | avval qulf ochiladi (ko'pi bilan 2 soniya kutiladi); yangi helper qolib ketgan qulf desktopidan `Default`ga qaytadi | ekran qulfda qolib ketmasin (V08C-10) |
| 2.4.2, 2.4.4 | siyosat bo'lmasa DNS sozlamasiga tegilmaydi; asl sozlama bir marta saqlanadi | siyosat yo'q bo'lsa adapterga asl DNS serverlari qaytariladi; proxy porti 60 soniya band bo'lsa va `fail_mode` `open` bo'lsa ham qaytariladi; administrator keyin o'zgartirgan sozlama eskisining o'rniga saqlanadi | boshqa xonaga ko'chirilgan kompyuter internetsiz qolardi (V06C-01, V04C-05) |
| 2.4.5 | DHCP serverlari, keyin qo'lda yozilganlari | qo'lda yozilgan server bo'lsa DHCP'niki so'ralmaydi; shlyuzi yo'q adapter oxirida; javob bergan server 5 daqiqa birinchi so'raladi; `SERVFAIL` va `REFUSED`dan keyin keyingi serverga o'tiladi | Windows'ning o'zi ham shunday qiladi (V02C-07, V06C-06) |
| 2.3 | so'rovlar 53000–53015 portlaridan ketadi | faqat firewall qoidasi yoqilganda (`FW_DNS_TRICK_OK`), hozir port tasodifiy; javobdagi savol solishtiriladi; `IN` bo'lmagan yoki bir nechta savolli so'rovga `NotImp` | Windows bu portlarni band qilsa internet uzilardi (V06C-02, V06S-08, V06S-09) |
| 2.4.8 | qorovul faqat DNS'ni ochadi | 45 soniyadan keyin ikkinchi marta qaraydi; osilgan agentni to'xtatadi, launcher uni qayta ishga tushiradi; agent ketma-ket 10 marta yiqilsa launcher `open` rejimida DNS'ni o'zi qaytaradi | osilgan agentni hech kim ko'rmasdi (V08C-05, V08C-11, V06C-04) |
| 3.2.6 | 120 soniyadan oldin uch marta yiqilsa oldingi versiyaga qaytiladi | faqat hali 120 soniya ishlamagan versiya uchun (`proved.txt`); dastur 5 daqiqa davomida umuman ishga tushmasa ham qaytiladi | oylar keyingi disk xatosi sog'lom versiyani "yomon" qilardi; antivirus o'chirgan versiyadan esa qaytilmasdi (V08C-04, V06C-03) |
| 5.5.2 | kengaytmalarni taqiqlash faqat Linor kengaytmasi majburiy bo'lganda | taqiq doim yoziladi; `ProxyMode = system`; ro'yxatdagi raqam `4701`; Brave, Vivaldi, Yandex va Chromium ham | do'kondagi VPN hamma qoidani chetlab o'tardi (V06S-01); `1` raqami maktabniki bo'lishi mumkin (V02C-14) |
| 5.5.4 | `ProxySettingsPerUser = 0` doim | proksi faqat foydalanuvchida bo'lsa yozilmaydi, `proxy_open` ko'rsatiladi; bor qulf ochilmaydi | proksi orqali ishlaydigan maktab internetsiz qolardi (V02C-06) |
| F.4, 7 | dars ruxsati har qanday yumshoq blokdan ustun | ruxsat faqat blok qoidasidan kam aniq bo'lmasa ustun | `google.com` ruxsati `gemini.google.com`ni ham ochardi (V02S-03) |
| 5.3.6 | xavfsiz qidiruv 4 ta tizimda | filtrini majburlab bo'lmaydigan qidiruvlar yopiladi (`unsafe_search`) | filtrsiz qidiruv ochiq qolardi (V02S-02) |
| 5.6.3 | himoyalangan nom siyosatga yozilmaydi | nom yoziladi; himoya fayl joyi bo'yicha (Windows, Program Files, Linor papkasi) | o'quvchi o'yinini `svchost.exe` deb nomlasa, uni yopib bo'lmasdi (V02S-06) |
| 5.4.4 | ichki ro'yxatlar: `ai`, `doh`, `games` | `bypass` (veb-proksi, VPN) qo'shildi, yangi xonada qat'iy | bitta proksi sayt hamma qoidani ochardi (V02S-05) |
| 5.2.6 | ishlab chiqish kengaytmasi har doim ishonchli | faqat debug build'da | uning kaliti repoda ochiq (V03S-09) |
| V09S-02 | `meta.admin_pw`dagi parol xeshi Boshqaruv ekranini yopadi | Administrator huquqi alohida kalitda (`PermitDoc.admin_pk`), kalit parol bilan shifrlangan `admin_key.json`da. Kundalik kalit faqat `teacher` rolini oladi | Xesh faqat oynani yopardi: ochiq noutbukda ilovaning kaliti parolsiz ham admin edi |
| V09S-02 | Yordamchi admin ruxsatnomasi | 0.9.1 va undan oldingi yordamchi adminlar yangi `.lnrteacher` so'rovi yuborib, yangi ruxsatnoma oladi (`permit_no_admin_key` xatosi buni aytadi). Egasining eski ruxsatnomasi parol kiritilganda o'zi almashadi | Eski faylda Boshqaruv kaliti yo'q |
| V09S-02 | Siyosat, ro'yxat, xona hujjati va yangilashni faqat `linor/admin/1` yetkazadi | Imzolangan hujjatlar mahalliy tarmoqda `linor/session/1` orqali ham boradi. Sayt ro'yxatining SHA-256 xeshi siyosatda (`BasePolicy.lists`), agent sessiyada faqat shu xeshli ro'yxatni oladi | Boshqaruv yopiq bo'lsa ham navbat ishlashi kerak (2539-qator), yetkazuvchining huquqi esa muhim emas: imzo tekshiriladi |
| V09S-02 | Administrator darsni `force` bilan egallaydi | `force` uchun Boshqaruv kaliti imzolagan `takeover` hujjati kerak (dars, o'qituvchi, vaqt). Boshqaruv yopiq bo'lsa ilova parolni so'raydi | Aks holda ochiq noutbuk boshqa o'qituvchining darsini parolsiz olardi |
| V12S-01 | Yig'ilgan fayl o'z nomi bilan saqlanadi (7.4.7) | Dastur va yorliqlarga (`exe`, `lnk`, `hta`, `url`...) `.txt` qo'shiladi, hamma faylga `Zone.Identifier` yoziladi. `js`, `bat`, `ps1`, `vbs` nomi o'zgarmaydi | `ish.docx.lnk` hujjat bo'lib ko'rinadi va o'qituvchi hisobida ishga tushardi. Skriptlar informatika ishlari |
| V01C-05 | Bitta kodga 200 ta javob | Bitta savolning takrori hisoblanmaydi, bitta manzilga 10 xil savol. Limit tugasa oyna aytadi | Kodni xato tergan to'rtta kompyuter limitni ikki daqiqada tugatardi |
| V11C-02 | PIN rejimida o'quvchi dars tugaganda ham tizimda qoladi (7.3) | Dars tugaganda har rejimda chiqariladi. Darsdan oldin kirgan o'quvchi qoladi. O'qituvchi 120 soniya yo'qolsa, PIN bilan kirgan o'quvchi qoladi va faqat boshqa dars boshlansa chiqariladi | Keyingi sinf oldingi o'quvchi nomida ishlardi; tarmoq uzilishi esa butun sinfni qayta PIN terishga majburlamasligi kerak |
| V11C-02 | Tizimga kirgan har o'quvchi "bor" (7.7) | Dars sinfidan bo'lmagan o'quvchi "boshqa sinfdan" deb ko'rinadi, "bor" deb o'qituvchi belgilaydi | Oldingi darsdan qolgan o'quvchi keyingi sinf davomatiga tushardi |
| V11C-03 | Davomat hozirgi sinf ro'yxatidan hisoblanadi | Sinf ro'yxati dars boshida `attendance`ga yoziladi (`present = 0`, `marked`). Eski darslar migratsiyada hozirgi ro'yxat bilan to'ldiriladi | Sinf almashsa, o'tgan darslar tarixi o'zgarardi |
| V11C-01 | Test natijasi faqat xotirada | Har javobdan keyin `quiz_runs`ga yoziladi, "So'rovnoma" oynasidagi "O'tgan testlar natijalari"dan ochiladi | Oyna yopilsa yoki tok o'chsa, butun sinfning ishi yo'qolardi |
| V11S-04 | Natija kompyuterga bog'langan | Natija (kompyuter, o'quvchi) juftligiga bog'langan, jadvalda sinf ham bor | Boshqa nom bilan kirgan o'quvchi oldingisining javoblarini olardi |
| V11C-08, V11C-06 | - | Yangiroq bazani eski ilova ochmaydi (`db_newer`). Migratsiyadan oldin `teacher.old.sqlite` nusxasi olinadi. Ishga tushish xatosi oynada chiqadi | Eski kod yangi jadvallarga yozib, ma'lumotni buzardi |
| V11C-18 | Hodisalar xonasi `agents`dan olinadi | `events.room_id` hodisa kelgan paytdagi xona. Xona o'chirilsa jurnali, darslari, davomati va test natijalari ham o'chadi, tasdiq matni buni aytadi | Ko'chirilgan kompyuterning tarixi yangi xonaga o'tib ketardi |
| V01S-01, H09-03, V13SC-04 | Bitta `RELEASE_PK`, kalit fayli ochiq hex (3.1) | `RELEASE_PKS` ro'yxati: asosiy va zaxira. Kalit fayli parol bilan shifrlanadi (`org_key.json` sxemasi). `package-*` ro'yxat bo'sh bo'lsa to'xtaydi | Yo'qolgan kalitni almashtirish uchun hamma kompyuterga borish kerak bo'lardi |
| V13SC-01..03, H09-07, H09-10 | Sertifikatsiz build ogohlantirish bilan tugaydi | Imzosiz build faqat `--unsigned` bilan, imzo `signtool verify` bilan tekshiriladi, `dist/SHA256SUMS`da xesh va commit. `--crash-on-start` reliz kaliti bilan ishlamaydi | Imzosiz yoki noma'lum koddan yig'ilgan fayl sinfga yetib borishi mumkin edi |
| V08C-02, V08C-06, V08C-07 | Setup faylni joyida yozadi, `identity.key`ni 10 soniya kutadi | Fayllar `.tmp` orqali almashtiriladi; oyna yopilsa service qayta ishga tushadi; yangi versiyaning `heartbeat`i 60 soniyagacha kutiladi; muzlatilgan kompyuterda `install` va `set-lan-ranges` rad etiladi | Yarim qolgan o'rnatish kompyuterni internetsiz qoldirardi, yiqilgan agent "Tayyor" deb ko'rinardi |
| H09-06, V08C-15, V08S-06 | Chiqish kodlari 0-10 | Yana 9 (boshqa o'rnatish ketmoqda), 11 (boshqa tashkilot), 3010 (qayta yuklash kerak). Yangi tashkilot nomi va kodi so'raladi (`--org`) | Skript qayta yuklash kerakligini bilmasdi, almashtirilgan xona fayli sezilmasdi |
| V08S-08 | `prepare-image` bajarilmasa hamma nusxa bitta kalit bilan chiqadi | Kalit yonida kompyuter belgisi (`identity.machine`, firmware UUID xeshi); boshqa kompyuterda kalit va tasdiq yangilanadi | Bitta tasdiq butun sinfga o'tardi |
| V04S-05, V08S-04 | - | Hamma dastur `/DEPENDENTLOADFLAG:0x800` bilan yig'iladi: DLL faqat `System32`dan | Flesh-diskka qo'yilgan `iphlpapi.dll` administrator huquqida ishlardi |
| V08C-08 | O'chirish muzlatish izlarini qoldiradi | Yangilanish sozlamalari, tez ishga tushirish va ish stolidagi yorliq qaytariladi; xato bo'lsa ma'lumotlar papkasi qoladi. UWF istisnolari qoladi: filtr o'chiq bo'lsa ta'siri yo'q | Windows va brauzer yangilanishlari doimiy o'chiq qolishi mumkin edi |
| H02-01 | Siyosat va o'quvchilar faqat admin ilovasida | Oddiy o'qituvchi ilovasi nashr qilingan siyosatni (`policy.get`, imzosi tekshiriladi) va PIN'siz o'quvchilar ro'yxatini (`roster.get`) xona kompyuteridan oladi. Ikkalasi `session` buyrug'i, internet orqali ham ishlaydi. Olingan siyosat alohida saqlanadi va hech qachon o'ziniki deb nashr qilinmaydi. Admin huquqi bor ilova ro'yxatni olmaydi | Oddiy o'qituvchida huquqlar, dasturlar, sinflar va joylar bo'sh edi: davomat, o'rinlar va dastur ochish ishlamasdi |
| H02-01 | — | O'quvchilar ro'yxati imzosiz: tasdiqlangan, lekin buzilgan kompyuter noto'g'ri ro'yxat bera oladi | Imzolangan hujjatda PIN xeshlari bor, uni oddiy o'qituvchiga berib bo'lmaydi |
| V10S-08 | O'quvchining ismi kompyuterdan olinadi | Ism o'qituvchi bazasidan olinadi. Bir kompyuterdan bir darsda ikki o'quvchi kirgan bo'lsa, davomatda belgi turadi | Bitta buzilgan kompyuter butun sinfni "keldi" qilib ko'rsata olardi |
| V11S-01 | Jurnal qatorlari kelganicha yoziladi | JSON obyekt bo'lmagan `detail` tashlanadi, kelajakdagi vaqt hozirgi vaqtga tushadi, matn uzunligi cheklangan. Bitta so'rovda 100 sahifa, kompyuter boshiga 500 000 qator | Bitta buzuq qator hamma hisobotni to'xtatardi |
| V11S-06 | Kirish oynasi hamma sinfni va kimda PIN borligini ko'rsatadi | Dars sinf bilan boshlansa, oyna faqat shu sinfni ko'rsatadi (`lesson.claim`dagi `class`), boshqa sinf o'quvchisini o'qituvchi biriktiradi. PIN maydoni hammada turadi, PIN borligi faqat kirishga urinilganda bilinadi | Istalgan o'quvchi butun tashkilot ro'yxatini va kimning nomidan PIN'siz kirish mumkinligini ko'rardi |
| V01S-05 | PIN 4 xonali | Yangi PIN 6 xonali, eskilari ishlaydi. Ro'yxat hamon butun tashkilot uchun bitta | Xeshdan 4 xonali PIN daqiqalarda topiladi. Xona bo'yicha alohida ro'yxat uchun "xona qaysi sinflarniki" degan sozlama kerak, u hozir yo'q |
| V05C-02 | Bitta kompyuterga berilgan qulf va ovoz saqlanmaydi | Dars holatida har kompyuterning o'z qulfi va ovozi turadi, xona buyrug'i ularni tozalaydi | Kabelni 10 soniya uzgan o'quvchining qulfi ochilib ketardi |
| V08S-03 | O'quvchi oynasida `single-instance` plagini (E.7) | Plagin olib tashlandi. Agent oynani ochishdan oldin uning begona nusxalarini to'xtatadi, oyna 20 soniya ulanmasa kartochkada `ui` muammosi ko'rinadi | O'quvchi bitta buyruq bilan oynani butun sessiyaga o'chirib qo'ya olardi |
| V08C-09 | Helper va o'quvchi oynasida log yo'q | Ular log qatorini `log` xabari bilan agentga beradi, agent uni `agent.log`ga yozadi: daqiqasiga 20 qator, qatorda 200 belgi | Oyna yoki qulf ochilmasa sababi hech qayerda qolmasdi |
| V06C-17 | Yiqilgan helper va oyna har 2 soniyada qayta ochiladi | Ketma-ket uchta tez yiqilishdan keyin kutish 1 soniyadan 30 soniyagacha o'sadi | Buzuq WebView2 kompyuterni doim band qilardi |
| V06C-12 | `file.data`dan keyin faylning hamma baytlari ketma-ket keladi | Har bo'lak `file.chunk` bilan keladi, oyna to'rttadan ortiq javobsiz bo'lak yubormaydi, agent `file.next` bilan keyingisini so'raydi | Katta fayl yig'ilayotganda so'rovnoma javobi va kirish kutib qolardi |
| V06C-16 | Kirgan o'quvchi faqat xotirada | `agent.db`da sessiya raqami, yuklanish vaqti va dars bilan turadi, agent shu sessiyada qayta ochilsa tiklanadi | Agent yangilansa yoki yiqilsa o'quvchi tizimdan chiqib qolardi |
| V06S-04 | PIN xatolari o'quvchi bo'yicha sanaladi | Kompyuter bo'yicha ham: 10 xatodan keyin 1, 2 … 10 daqiqa kutiladi. `login_fail` hodisasi jurnalga yoziladi | Ro'yxat bo'ylab PIN terish cheklanmagan edi |
| V06S-07 | Mahalliy dasturga navbat cheksiz | 256 xabardan keyin o'qimaydigan ulanish tashlanadi, qo'l ko'tarish soniyasiga bir marta | SYSTEM jarayon xotirasini to'ldirish mumkin edi |
| V08C-19 | O'quvchida bitta xabar oynasi | Xabarlar navbatda: o'qituvchi xabari fayl xabaridan oldin, sanoqli ogohlantirish hammasidan oldin turadi va keyin oldingisi qaytadi | "Fayl keldi" yozuvi o'qituvchi topshirig'ini yopib qo'yardi |
| V11C-09 | Savolni hech kim olmasa ham test keyingisiga o'tadi | Test kutadi va savolni qayta beradi. Qayta ulangan kompyuter joriy savolni qolgan vaqt bilan oladi (10 soniyadan kam qolgan bo'lsa olmaydi) | Tarmoq uzilsa butun test bir zumda javobsiz tugardi |
| H02-02 | Imtihon paytida "Darsni tugatish" darhol ishlaydi | "Imtihonni ham tugatish" yoki "Cheklov … gacha qolsin" so'raladi, ikkinchisida natija oynasi cheklov vaqtini aytadi | O'qituvchi imtihon tugadi deb o'ylardi, kompyuterlar esa cheklovda qolardi |
| V01C-01, V01C-09 | `linor.sqlite` ochilmasa agent ishga tushmaydi | Buzilgan yoki yangiroq versiyaning bazasi `.bad` bo'ladi va yangisi ochiladi (`meta` saqlanadi), boshqa xatoda jurnal xotirada turadi. Bazaga bitta ulanish, `synchronous=FULL` | Jurnal yordamchi narsa: usiz ham qulf va siyosat ishlashi kerak |
| V01C-02 | O'qituvchi oxirgi qator raqamini eslaydi | `log.pull` javobida jurnalning nomi (`epoch`), eng katta raqami va kompyuter soati bor. Nom o'zgarsa yoki raqam kichraysa jurnal boshidan olinadi, takror qatorlar yozilmaydi | Yangi bazada raqamlar 1 dan boshlanadi va hodisalar jimgina yo'qolardi |
| V01C-06 | Eski qatorlar har kuni soat bo'yicha o'chiriladi | Soat dastur yig'ilgan kundan orqada bo'lsa o'chirilmaydi; soat saqlash muddatidan ko'proq oldinga sakrasa bir kun kutiladi. 10 daqiqadan ko'p xato soatli kompyuterning oxirgi 12 soatdagi qatorlari o'qituvchi soatiga keltiriladi | Bir marta noto'g'ri soat butun jurnalni o'chirardi |
| V01S-04 | Har yangi sayt nomi jurnalga yoziladi | 30 soniyada 200 qator, qolgani bitta `dns_flood` qatorida son bo'lib turadi | O'quvchi minglab nom so'rab boshqa qatorlarni siqib chiqara olardi |
| V01C-10, V01S-06 | Tarqatuvchining ruxsati aniq soat bilan, istalgan namoyishga | Muddatda 24 soatlik og'ish hisobga olinadi, ruxsat faqat o'zining `demo_id`siga yaraydi | Soati xato kompyuterda namoyish ochilmasdi; bitta ruxsat butun dars boshqa rasm ko'rsatishga yetardi |
| V01S-07 | Xato soatli kompyuter muddatni faqat yig'ilgan kun bilan solishtiradi | Oxirgi olingan siyosat va bekor qilish hujjatining sanasi ham hisobga olinadi | Eski versiyada muddati o'tgan ruxsatnoma cheksiz ishlardi |
| V02C-08 | Siyosatda format raqami yo'q | `format` maydoni (`POLICY_FORMAT`). Yangiroq formatni agent `unsupported` bilan rad etadi va borini saqlaydi; diskdagi yangiroq siyosat `.bad` bo'lmaydi, oldingisi (`policy_base.prev.json`) ishlaydi. Chegaralar faqat qabul qilishda tekshiriladi | Yangi versiyadan qaytarilgan kompyuter siyosatsiz va internetsiz qolardi |
| V09C-01 | Bekor qilish ro'yxatining raqami 1 dan boshlab o'sadi | Raqam soat bo'yicha: `max(oldingi + 1, hozirgi soniya)`. Zaxira nusxasida ro'yxat ham bor. Egasining ilovasi ro'yxatini almashtirishdan oldin kompyuterdagisini o'qib, bilmaganlarini qo'shadi | Zaxiradan tiklangan ilova ishlatilgan raqamni qayta berardi va kompyuterlar yangi ro'yxatni olmasdi |
| V09C-05 | Xona hujjatida versiya yo'q | `issued_ms`. Agent eskisini `conflict` va o'zidagi hujjat bilan qaytaradi, ilova yangisini o'ziga yozib oladi | Eski nusxali ilova rele manzilini qaytarib qo'yardi |
| H01-02 | `revocations.get/put` faqat tasdiqlangan kompyuterda | Tasdiqdan oldin ham ishlaydi; tasdiqlash ro'yxatni birinchi yuboradi; `.lnrroom` faylida ham bor. Kod bilan ulanganda ro'yxat javobga sig'maydi, u ilova kompyuterni ko'rganda 30 soniya ichida ketadi | Yangi kompyuter bekor qilingan yordamchi adminga ishonardi |
| V09S-04 | Zaxiraning kalitdan boshqa qismi ochiq matn | `v: 2`: hammasi tashkilot kalitidan olingan kalit bilan XChaCha20-Poly1305'da. Eski ochiq fayl o'qiladi, lekin ilova yangi zaxira so'raydi | Fleshkani topgan odam bolalar ismi va PIN xeshlarini o'qir, faylni bildirmay o'zgartira olardi |
| H04-06, V09C-14 | `%APPDATA%\Linor\Teacher` | `%LOCALAPPDATA%\Linor\Teacher`, eski papka bir marta ko'chiriladi. O'chirishda "ilova ma'lumotlarini o'chirish" belgilansa bu papka ham o'chadi | Ko'chadigan profil bazani serverga nusxalardi va ikki kompyuter bir-birinikini bosib yozardi |
| D.7, 8.1, 8.2 | Ruxsatnoma eskisi bilan yonma-yon amalda qoladi | Yangi ruxsatnoma o'sha odamning eskilarini bekor qiladi (oynada aytiladi); "Uzaytirish" bekor qilmaydi | Rol yoki xona kamaytirilganda eski fayl huquqni qaytarar edi (H01-01) |
| 8.1 | Ruxsatnoma internetda ham ishlaydi | `PermitDoc.net` belgisi, standarti `true`; bekor qilish ro'yxati internet orqali ham boradi | O'g'irlangan noutbukni masofadan cheklash (H01-05). 0.9.1 agenti belgini bilmaydi |
| 8.1.7 | Boshqa administrator siyosati hujjati ko'chirib olinadi | Sozlamalari olinib, o'z imzomiz bilan keyingi raqamda chiqadi; imzolovchisi ketgan siyosat Boshqaruv ochilganda qayta imzolanadi | Yordamchining ruxsatnomasi tugasa, yangi kompyuter siyosatni rad etib, qoidasiz qolar edi (H01-03) |
| 8.7 | Zaxirada davomat yo'q | Sinfli darslar va davomat bor; import qilingan ro'yxatlar yo'q, bu matnda aytilgan | Davomat hisobot hujjati (V09C-04). Ro'yxat fayli katta bo'lishi mumkin va qayta yuklash oson |
| 8.1.1 | `replace_my_permit` faqat qo'shadi | Faylda yo'q xona yashiriladi (`rooms.hidden`), kompyuter ro'yxatdan chiqadi, jurnal qoladi | Eski nom va o'chirilgan kompyuterlar o'qituvchida abadiy turar edi (V09C-06) |
| D.7 | DPAPI ochmasa ilova ochilmaydi | Eski kalit `.bad` bo'lib chetga suriladi, yangisi yaratiladi, ilova yangi ruxsatnoma so'raydi | Windows paroli tiklanganda ilovaga umuman kirib bo'lmasdi (V09C-07) |
| 5.4 | Administrator istalgan ro'yxatni yubora oladi | Siyosat xeshini yozgan ro'yxat faqat o'sha xesh bilan olinadi | Ro'yxatni siyosatsiz bo'shatish mumkin edi (H01-09) |
| 1.8 | Hamma oynada hamma buyruq ochiq | Buyruqlar Tauri ruxsatlari bilan bo'lingan: `view-*` oynasiga 9 tasi beriladi; ro'yxat `build.rs`da `main.rs`dan olinadi | O'quvchi ekrani oynasi boshqaruv buyruqlarini chaqira olmasin (V09S-09) |
| V05S-02 | 16 ta joy hammaga umumiy | Bitta kalitga 6 ta (ortiqchasida o'zining eng eskisi uziladi), internetga 8 ta, administratorga 2 ta zaxira. Audit 4 ta degan edi | Bitta ilova shu kompyuterga bir vaqtda sessiya, boshqaruv, ro'yxat va yangilanish ulanishini ochadi; 4 ta kam bo'lib, asosiy ulanish uzilardi |
| V05S-08 | Xato ulanishlar IP bo'yicha bloklansin | Blok kalit bo'yicha qoldi; kutayotganlarga umumiy chegara, ruxsatnomagacha kichik bufer va xatolar ro'yxatiga qattiq chegara qo'yildi | Maktabda sinf boshqa tarmoqda bo'lsa, hamma o'qituvchi bitta manzildan keladi: begona hammani bloklatib qo'yardi |
| V05S-04 | PLAN 8.5.1: xonadan chiqarilganda jurnal qoladi | Jurnal o'chiriladi va diskdan ham tozalanadi | Keyingi xona oldingi o'quvchilarning ismi va saytlarini o'qirdi |
| V05S-10, V05S-11 | Boshqarish va jurnalni o'qish yozilmaydi | `input_on`, `input_off`, `log_pull` hodisalari (`log_pull` har ulanishda bir marta); boshqaruv ham "ko'rilmoqda" belgisini yoqadi | O'quvchi va administrator kim nima qilganini ko'rishi kerak |
| V10S-03 | 6.6: tarqatuvchi kompyuter kadrlarni o'zgartirmay uzatadi | Har bir plitka o'qituvchi kaliti bilan imzolanadi (namoyish, rasm raqami, joyi va o'zi). Kadr emas, plitka: tarqatuvchi har kompyuterga boshqa to'plam yuboradi. Imzoni bilmaydigan (0.9.1 va eski) kompyuterga to'g'ridan-to'g'ri oqim boradi; eski o'qituvchi ilovasining tarqatuvchi orqali namoyishini yangi agent ko'rsatmaydi | Tarqatuvchi o'quvchi qo'lida: u butun sinfga o'qituvchi nomidan istagan rasmni ko'rsata olardi |
| V10S-06 | Namoyish va mikrofon belgisi "Xona" sahifasida | Panel hamma sahifada va ekran oynalarida, vazifalar panelida qizil nuqta; namoyish paytida asosiy oyna suratga olinmaydi. O'quvchi ekrani oynasi yashirilmaydi | PIN'lar va jurnal sinfga ko'rinib qolardi. O'quvchi ishini sinfga ko'rsatish esa odatiy ish |
| V12S-02 | Boshqa administrator siyosatining raqami shundayligicha qabul qilinadi | Ilovada ham agentdagi chegara: tashkilot kaliti imzolamagan hujjat ma'lum raqamdan 1000 tagacha uzoq bo'lishi mumkin. Bekor qilingan administratorniki ham shu chegarada hisobga olinadi, lekin "qabul qilish" taklif etilmaydi | Bitta hujjat hamma raqamni tugatib, nashrni butunlay to'xtatardi. Butunlay hisobga olinmasa, uning siyosati ustidan yozib bo'lmasdi |
| V12S-03 | Versiya topish javobidan olinadi | Faqat ulanishdagi (`hello`) versiya saqlanadi; topish javobidagi farq kompyuterdan qayta so'rashga sabab bo'ladi (30 s) | Topish javobi versiyani imzolamaydi: begona hamma kompyuterni "yangi" qilib ko'rsata olardi |
| V12S-04 | Bitta kompyuter orqaga qaytsa, paket hamma uchun yopiladi | Administrator "Bu kompyuterlarsiz davom etish"ni tanlay oladi; keyingi qaytish yana to'xtatadi | Bitta egallangan kompyuter butun maktabni eski versiyada ushlab turardi |
| V12S-06 | 7.4.7: papka nomi o'quvchi ismi | "Ism (kompyuter)"; bitta o'quvchi ikki kompyuterda bo'lsa ogohlantiriladi | Ism PIN'siz kirishda isbot emas |
| H03-02 | sayt bo'limi qoidasi (`/` bilan) kengaytmada | kengaytmasi ulanmagan brauzer ochiq bo'lsa kartochkada ogohlantirish; qoida yozilganda izoh | Kengaytma do'konda yo'q (B-6), qoida jim ishlamasdi |
| H03-04 | rele manzili faqat `https://server` | `https://server/?token=...` ham mumkin; token `Authorization` sarlavhasida ketadi, log va jurnalga yozilmaydi; `install.sh` `RELAY_TOKEN` oladi | Bitta satr: hujjat, baza va oyna o'zgarmaydi |
| H03-06 | — | reliz `~` bilan yig'iladi (`--remap-path-prefix`), paket uy papkasi yo'lini topsa to'xtaydi | Dasturda yig'gan odamning ismi qolardi |
| V04S-03 | desktop faqat qulfda tekshiriladi | har soniyada; `Default`ga qaytarish va 60 soniya ogohlantirish | O'quvchi ko'rinmas desktopga o'tib nazoratdan chiqardi |
| V04C-01 | 7.5.4: ovoz helper chiqqanda qaytadi | `state/muted` belgisi: keyingi helper ovozni oladi va qaytaradi; o'chirilgan har bir qurilma eslab qolinadi | Kompyuter o'chirilsa jim qolardi. Ovozni oldindan o'zi o'chirgan o'quvchida ham u yoqiladi |
| V04S-08 | 7.9.4: bufer tozalanadi | ustiga Win+V tarixi HKLM siyosati bilan yopiladi va avvalgi qiymati qaytariladi | Oldindan nusxalangan matn tarixda qolardi |
| 5.7 | `Linor Block DNS` manba porti bo'yicha | qoida `LocalUser` bo'yicha: faqat sessiyadagi foydalanuvchilar to'siladi, SYSTEM (agent) o'tadi | manba portini istalgan dastur tanlay oladi (V02S-09); sinalmaguncha o'chiq |
| 5.6.4 | `Exe` va `Script` to'plamlari | `Appx` (imzolilar) va `Msi` (administratorlar) ham bor; `mshta`, `wscript`, `cscript`, .NET yig'uvchilari dasturlash rejimidan tashqarida yopiq; maktabning oldingi siyosati saqlanib, o'chirishda qaytariladi | ochiq qolgan yo'llar va o'chib ketgan maktab siyosati (V02C-11, V02S-08) |
| 5.4 | — | "Faqat shu saytlar" uchun to'rtta tayyor to'plam (Classroom, YouTube, Wikipedia, Scratch) | sayt bog'liq manzillarsiz ochilmaydi (V02C-05) |
| 5.2 | `request_access` javobsiz | javob (`re`) bor: so'rov dars va o'qituvchi bor paytda, haqiqatan yopiq sayt uchungina ketadi | "yuborildi" yozuvi yolg'on edi (V03C-01, V03S-05) |
| 5.2 | sahifa jurnalida to'liq manzil | manzilning uzun yoki kalitga o'xshagan qismlari `…` bilan almashadi | havoladagi maxfiy qism jurnalda ochiq turardi (V03S-08) |
| 2.4.8 | noto'g'ri `hello`lardan keyin ulanish sababsiz yopiladi | javob `unauthorized` / `blocked`; muddati o'tgan ruxsatnoma hisobga olinmaydi; o'qituvchi ilovasi rad etilgan ruxsatnoma bilan daqiqada bir marta urinadi | admin ruxsatnomani uzaytirgach, xona 5 daqiqa kutib qolardi (V05C-03) |
| 2.6.6 | 4 ta `events.sub` | dars egasi joy egallamaydi | begona ilovalar dars egasini hodisalarsiz qoldirardi (V05C-04) |
| 1.4 | shu o'qituvchining yangi darsi eskisining o'rnini oladi | eski dars to'liq tugaydi (`release`), keyin yangisi boshlanadi | oldingi sinf o'quvchisi va namoyishi qolib ketardi (V05C-11) |
| 3.2.6 | 2 daqiqa ichida 3 marta tugagan versiya qaytariladi | chegara 10 daqiqa; yangi versiya 5 daqiqada tarmoqni ocholmasa o'zi tugaydi | aloqasiz versiyaga tuzatilgan paketni ham yuborib bo'lmasdi (V06C-05) |
| 3.5.5 | Windows'ning yangi yuklanishi soatdan aniqlanadi | reestrdagi vaqtinchalik (volatile) kalitdan | CMOS batareyasi o'lgan kompyuterda hisob buzilardi (V06C-08) |
| 3.5.1 | overlay hajmi erkin | 0 yoki 1–64 GB; diskda 5 GB qolmasa yoki xotiraning yarmidan oshsa muzlatilmaydi; yuklangach 10 daqiqada ikki marta ketma-ket to'lsa kompyuter eritiladi | "8" yozilsa xona qayta-qayta yuklanardi (V02C-09, V06C-11) |
| 3.5.1 | Defender uchun bitta reestr istisnosi | xizmat kalitlari, domen paroli va vaqt zonasi ham | yangilangan Defender ishlamay qolishi mumkin (V02C-10); UWF hali sinalmagan |
| 1.9 | `shutdown /t N` | agent o'zi kutadi, keyin `shutdown /t 0 /f` | o'quvchi `shutdown /a` bilan bekor qilardi (V06S-03) |
| 1.9 | ilova o'chsa dars yo'qoladi | dars, qulf, qatlam va imtihon har 2 s da `meta.lesson`ga yoziladi; qayta ochilganda yoki 12 daqiqadan uzoq uyqudan keyin ilova davom ettirishni so'raydi, javobgacha hech narsa yuborilmaydi | imtihon paytida qulagan ilova sinfni nazoratsiz qoldirardi; uyqudan keyin eski dars o'zi qaytmasin (V10C-02, V10C-03) |
| 6.2 | tarqatuvchi namoyish boshida bir marta tanlanadi | o'z oqimini oladigan kompyuterlar 2 tadan oshsa, tanlov qayta o'tadi; almashgan tarqatuvchi qayta ulanmaydi | hamma LAN'dan internetga o'tsa, har biriga alohida oqim ketardi (V10C-01, V10C-05) |
| 6.1 | qayta ulanish oralig'i doimiy | LAN: 1, 2, 4, 10 baravar; internet: 1, 2, 4 baravar; ±20 % tasodif; boshlangan internet urinishi kesilmaydi | xona birdan qaytganda hamma bir paytda urinardi (V10C-10, V10C-11) |
| 6.5 | QUIC yuborish oynasi standart | 256 KiB | sekin yo'lda eskirgan kadrlar navbatda turardi (V10C-07); haqiqiy sekin tarmoqda o'lchanmagan |
| 1.9 | dars tugashi bir marta yuboriladi | javob bermagan kompyuterga qayta ulanganda yana aytiladi, nomi o'qituvchiga ko'rsatiladi | kompyuter 2 daqiqa qulflangan qolib, o'qituvchi bilmasdi (V10C-08) |
| 7.3 | o'rin bo'yicha biriktirish bir marta | rad etilsa 20 s dan keyin va yangi ro'yxatdan keyin takrorlanadi, sababi kartochkada | ro'yxat kech kelgan kompyuterda dars o'quvchisiz o'tardi (V10C-06) |
| 2.5 | ovoz holati faqat buyruq | `status.muted` bor, ilova farq qilsa qayta yuboradi | qayta ulangan kompyuterda ovoz ochiq qolardi (V10C-15) |
| 4.4 | ishlar hozirgi o'quvchidan yig'iladi | shu darsda kirgan hamma o'quvchining papkasidan | dars o'rtasida almashgan o'quvchining ishi qolib ketardi (H02-03) |
| 7.6 | qulf ustida so'rovnoma ochiladi | qulf paytida so'rov rad etiladi (`screen_locked`), o'quvchiga xabar va quvvat ogohlantirishi qulf matnida yoki ochilgach ko'rinadi | o'quvchi ko'rmagan savolga "javob bermadi" bo'lardi (H02-04) |
| 1.10 | sayt/dastur ochish javobsiz | o'quvchi ilovasi natijani qaytaradi (`rid`, 5 s) | "Bajarildi" deyilib, hech narsa ochilmasdi (H02-05) |
| 2.3 | xonada bir xil PC nomi mumkin | nom xonada yagona | natijalar va jurnalni ajratib bo'lmasdi (H02-10); eskidan bir xil nomlar o'zi o'zgartirilmaydi |
| F.9.5 | eski loglar ilova ochilganda o'chiriladi | ochilganda va har 6 soatda; darslar, davomat, test natijalari va amallar tarixi 400 kundan keyin; o'chirilgan qatorlar fayldan ham chiqadi (`secure_delete`, WAL bo'shatiladi, yarmidan ko'pi bo'sh fayl dars bo'lmaganda qayta yoziladi) | yopilmaydigan ilovada muddat ishlamasdi, davomat abadiy qolardi (V11S-03, V11S-07) |
| 5.8.3 | "page" bo'lsa faqat undan hisoblanadi | manba har kompyuter uchun alohida: `page` bo'lmasa DNS | bitta kengaytmali kompyuter qolgan hammasini hisobotdan chiqarardi (V11C-11) |
| 5.8.4 | `app` qatori faqat oyna o'zgarganda | faol ishda har 4 daqiqada takrorlanadi, tanaffus yoki chiqishda `app_end` yoziladi | bitta oynadagi butun dars 5 daqiqa hisoblanardi (V11C-12); eski agentda avvalgidek |
| 7.7 | davomatda oxirgi 100 dars | sinf va sana filtri, davr uchun har sinfga bitta varaq (o'quvchi × dars) | chorak boshidagi darslarga yetib bo'lmasdi (V11C-04) |
| 7.1 | o'quvchi faqat faolsiz qilinadi | faolsizining PIN'i darhol o'chadi, "O'chirish" butun izini yo'q qiladi; sinf butunlay ko'chiriladi; importda takror va faolsizlar nomi bilan chiqadi | o'chirish huquqi bajarilmasdi (V11S-02, H11-05), yangi o'quv yilida nusxa ko'payardi (V11C-13) |
| 8.7 | tiklangan ro'yxat raqami zaxiradagidek | 100 ga oshiriladi, sahifa qayta nashrni so'raydi | teng raqamli yangi ro'yxat kompyuterda rad etilib, "yetkazildi" deyilardi (V11C-14) |
| 7.1.4 | PIN kartalari sahifa ichida | ilova darajasida, tasdiq bilan yopiladi; Boshqaruv o'zi qulflansa ham qoladi | butun maktab PIN'i Escape bilan yo'qolardi (V16SC-03); kartalar ekranda qoladi, shuning uchun chop etgach yopish kerak |
| F.9 | baza butunligi tekshirilmaydi | ochilganda fonda `quick_check`; buzilgan bo'lsa qizil ogohlantirish chiqadi va tozalash to'xtaydi | jurnal yozilmayotgani kech bilinardi (H04-02); avtomatik ta'mirlash va haftalik nusxa yo'q |
| 7.9 (audit V11C-15) | Imtihonda faqat ko'ringan qoidabuzarlik yoziladi | "Uzilishlar" ro'yxati bor: qaysi kompyuter, qachondan qachongacha kuzatilmagan (10 soniyadan qisqasi yozilmaydi). Ilovaning o'zi yopilib qolgan vaqt ham uzilish. Faylga saqlashda shu vaqtning `app` yozuvlari jurnaldan olinadi va ruxsat etilmaganlari qo'shiladi | "Qoidabuzarliklar: 0" hamma vaqt kuzatilgan degani emas edi: kabelni sug'urish iz qoldirmasdi |
| 7.9 (audit V15SC-01) | Andoza — faqat qoidalar | Ruxsat etilgan dasturlar va ovoz `templates.extra` ustunida (8-sxema), zaxirada ham bor; kompyuterga yuborilmaydi | Andoza tanlanganda dasturlar bo'sh chiqib, brauzer ham "qoidabuzarlik" bo'lardi |
| 2.8 (audit V12C-07) | `guard.lesson.apply` da andoza to'liq muddat bilan qo'llanadi | Ixtiyoriy `duration_ms`: muddatni faqat qisqartiradi | Internetdagi kompyuter imtihon oxirida qayta ulansa, cheklovni boshidan olardi |
| 7.1.3 (audit V11C-19) | CSV darhol yoziladi, xatolar soni aytiladi | Avval ko'rib chiqish oynasi, xato qatorlarning raqami (10 tagacha), sarlavha qatori tashlanadi, yopilmagan qo'shtirnoq butun importni to'xtatadi; takror bo'shliq va apostrof turiga qaramay topiladi | Bitta yopilmagan qo'shtirnoq yuzlab o'quvchini bitta xatoga aylantirardi |
| 7.4 (audit V12C-06, V12C-10) | Uzatish natijasi hamma kompyuter tugagach keladi | Holat ilovada turadi (`files_status`), oyna uni har soniyada so'raydi: yopib qayta ochsa ham davomi ko'rinadi. Bir vaqtda bitta uzatish, "To'xtatish" bor. Uzilgunicha yetgan fayllar soni xato bilan birga aytiladi | O'qituvchi 0 fayl deb o'ylab qayta yuborardi va o'quvchida nusxalar ko'payardi |
| 7.4.6 (audit V12C-06) | Band nomga raqam qo'shiladi | Xuddi shu mazmunli fayl ikkinchi marta yozilmaydi | "Hammasiga" qayta yuborish muvaffaqiyatli kompyuterlarda ham nusxa yaratardi |
| 7.4.7 (audit V12C-11) | `Linor\xona\sana\o'quvchi` | Orada sinf papkasi bor, sinf tanlanmagan bo'lsa dars boshlangan vaqt (`10-35`); bitta yozib bo'lmagan fayl "olinmadi" bo'ladi, qolganlari davom etadi | Kun davomida uch sinfning ishlari bitta papkada aralashardi |

## Wine'da tekshirib bo'lmaydigan xatti-harakatlar

- Pipe nomini birinchi nusxa bayrog'i bilan band qilish va pipe ACL'i (`taken_name_is_an_error`, `interactive_user_can_only_be_a_client` testlari Wine'da `--skip` qilinadi; haqiqiy Windows'da GitHub Actions tekshiradi).
- 0-sessiya va SYSTEM akkaunti: helper serverni tekshirganda ulanishni rad etadi, bu to'g'ri xulq. Qulf oqimi tekshiruvsiz vaqtinchalik helper bilan sinaldi.
- `SwitchDesktop`, Keyboard Filter, firewall, ACL.
