# Linor — bajarish rejasi (Phase → Stage → Point)

Dec 22, 2026 · @Sadikov Kamal Oktyabr oʻgʻli

## A. Ijrochi model uchun qoidalar

Bu hujjat Linor dasturini noldan qurish uchun yagona manba. A–F bo’limlar qat’iy shartlar, Phase 0–8 esa ketma-ket bajariladigan ishlar. Har ish uch darajada raqamlangan: Phase.Stage.Point (masalan, `1.3.4`).

### A.1 Odam (loyiha egasi) uchun

1. Har seansda modelga uchta narsa beriladi: A–F bo’limlar to’liq, joriy Stage matni, repozitoriyning joriy holati.
2. Modelga bir seansda bitta Stage topshiriladi. Stage tugagach, uning “Tekshiruv” ro’yxatini o’zingiz qo’lda o’tkazasiz.
3. Tekshiruv o’tmasa, keyingi Stage boshlanmaydi. Natija `docs/TESTLOG.md` ga yoziladi.

### A.2 Ish tartibi (model uchun)

1. Har safar faqat bitta Point bajar. Point tugamaguncha keyingisiga o’tma.
2. Tartib qat’iy: Phase, Stage va Point raqam tartibida. Sakrash va o’rin almashtirish yo’q.
3. Har Point’dan keyin `scripts/check.ps1 -Fast` xatosiz o’tishi shart: u faqat shu Point’da o’zgargan crate va paketlarni tekshiradi (0.1 ning 9-pointi). Har Stage’ning oxirgi Point’idan keyin `scripts/check.ps1` to’liq rejimda ham o’tishi shart: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `pnpm -r lint`, `pnpm -r typecheck`, `pnpm -r test`.
4. Har Point alohida commit. Xabar formati: `P<phase>.S<stage>.<point>: <inglizcha qisqa tavsif>`. Misol: `P1.S3.4: add permit verification`.
5. “Tekshiruv” ro’yxatini model bajarmaydi va natijasini o’zi to’qimaydi. `docs/TESTLOG.md` ga faqat odam aytgan natija yoziladi.

### A.3 Noaniqlik va to’siq

1. Bu hujjatda (A–F bo’limlar va Phase matni) yozilmagan narsani o’ylab topma. Yangi funksiya, kutubxona, port, fayl formati, jadval ustuni qo’shma.
2. Point’ni yozilganidek bajarib bo’lmasa (API yo’q, Windows ruxsat bermaydi, test o’tmaydi), to’xta. `docs/BLOCKERS.md` ga yoz: Point raqami, kutilgan natija, amaldagi natija, xato matni, bitta yoki ikkita muqobil. Odam javobini kut.
3. Kutubxona API nomi shu hujjatdagidan farq qilsa, xulqi bir xil bo’lgan eng yaqin API’ni ishlat. `docs/DECISIONS.md` ga yoz: Point raqami, hujjatdagi nom, ishlatilgan nom, sabab. Bu to’siq emas, ish davom etadi.
4. Ziddiyat bo’lsa ustuvorlik: A–F bo’limlar, keyin Phase matni, keyin koddagi izohlar. Phase matni A–F ni kengaytirishi mumkin: yangi maydon, `meta` kaliti, xabar turi, fayl maydoni yoki konstanta qo’shishi ziddiyat emas va to’siq bo’lmaydi. A–F faqat to’g’ridan-to’g’ri qarama-qarshilikda ustun turadi, ya’ni bitta narsa uchun ikki xil qiymat yoki qoida yozilgan bo’lsa.
5. Kutubxona versiyasi: `cargo add <nom>` va `pnpm add <nom>` bilan o’sha kundagi barqaror versiya olinadi va lock faylda qotiriladi. Faqat B.7 jadvalida versiya ko’rsatilgan bo’lsa, o’sha versiya olinadi.

### A.4 Kod qoidalari

1. Til: kod, identifikatorlar, izohlar, commit va log xabarlari ingliz tilida. Foydalanuvchi ko’radigan har bir matn tarjima faylida turadi (F.6).
2. Rust: edition 2021. `unsafe` faqat `linor-win` crate’ida ruxsat etiladi, har `unsafe` blok ustida `// SAFETY:` izohi bo’ladi. Qolgan crate’larda `#![forbid(unsafe_code)]`.
3. Xatolar: kutubxona crate’larida `thiserror`, bajariladigan dasturlarda `anyhow`. `unwrap()` va `expect()` faqat testlarda ishlatiladi.
4. Async: `tokio` (multi-thread runtime). Bloklovchi ish `tokio::task::spawn_blocking` ichida.
5. Log: `tracing` va `tracing-appender` (kunlik fayl, 14 kun saqlanadi). Kalit, PIN, parol, URL’ning `?` dan keyingi qismi logga yozilmaydi.
6. Vaqt: hamma joyda UTC, Unix millisekund, turi `i64`, maydon nomi `_ms` bilan tugaydi.
7. Identifikator: UUID v4, kichik harfli satr. Kalitlar kichik harfli hex satr.
8. Konstanta: B bo’limdagi har qiymat `crates/linor-core/src/consts.rs` faylida turadi. Boshqa joyda qattiq yozilgan port, yo’l yoki nom bo’lmaydi.
9. Test: sof mantiq (qoida moslash, siyosat qatlamlari, imzo, protokol kodek) uchun unit test majburiy. Kerakli testlar har Stage’ning “Testlar” deb boshlanadigan Point’ida sanab o’tilgan; ular shu Stage’ning tegishli Point’lari bilan birga yoziladi.
10. Frontend: TypeScript `strict`, React funksional komponentlar, holat `zustand`da, Rust bilan aloqa faqat Tauri `invoke` va `Channel` orqali. `any` turi taqiqlangan.

### A.5 Buzilmaydigan xavfsizlik qoidalari

1. Maxfiy kalit hech qachon tarmoqqa, logga va UI’ga chiqmaydi.
2. Agent faqat D bo’limdagi tekshiruvdan o’tgan ulanishdan buyruq qabul qiladi.
3. Doimiy sozlamani o’zgartiradigan (admin) buyruqlar faqat LAN endpoint’da qabul qilinadi (E.1).
4. O’quvchi UI’si ishonchsiz deb hisoblanadi. Undan kelgan har so’rovni service tekshiradi.
5. Klaviatura bosishlari, parollar va clipboard matni hech qachon yig’ilmaydi.
6. Kuzatuv ochiq: agent ishlayotganda tray’da belgi ko’rinadi; ekran tasviri uzatilayotgan butun vaqt davomida (kichik ekranlar, katta ko’rish, masofadan boshqarish) belgi `viewing` rangida turadi.
7. SYSTEM huquqli jarayonlar (agent, helper, launcher) foydalanuvchi yoza oladigan joylardagi (`C:\LinorData`, foydalanuvchi profili) fayl va papkalarni ochmaydi, yaratmaydi, o’qimaydi, ko’chirmaydi va o’chirmaydi. Bunday har amal foydalanuvchi tokeni bilan ishlaydigan UI jarayonida bajariladi. Yagona istisno 3.5 da yozilgan: `C:\LinorData` papkasining o’zini yaratish va uning huquqlarini qo’yish.

### A.6 “Tayyor” ta’rifi

- **Point tayyor:** kod kompilyatsiya bo’ladi, lint toza, yozilgan testlar o’tadi, Point matnida aytilgan narsa to’liq bajarilgan.
- **Stage tayyor:** barcha Point tayyor va “Tekshiruv” ro’yxatini odam o’tkazgan.
- **Phase tayyor:** barcha Stage tayyor va Phase oxiridagi “Dars sinovi” haqiqiy darsda o’tgan.

## B. Qat’iy qarorlar va konstantalar

Linor ikki dasturdan iborat: o’quvchi kompyuteridagi Linor Student va o’qituvchidagi Linor Teacher. Server yo’q: har bir agent o’zi server, sozlamalarning asl nusxasi admin ilovasida turadi.

### B.1 Arxitektura qarorlari

Bu qarorlar muhokama qilinmaydi va o’zgartirilmaydi.

1. Hamma narsa noldan yoziladi. Veyon, LiveKit, WebRTC, PostgreSQL va Node.js server ishlatilmaydi.
2. Server yo’q. Har bir o’quvchi kompyuteridagi agent o’zi tinglaydi, o’qituvchi ilovasi unga to’g’ridan-to’g’ri ulanadi.
3. Transport `iroh` (QUIC, qurilma kaliti bo’yicha ulanish). LAN’da to’g’ridan-to’g’ri IP manzil ishlatiladi. Internet yo’li (rele) faqat Phase 6 da qo’shiladi.
4. O’quvchi kompyuteri: Windows 11 x64, Enterprise yoki Education nashri (LTSC va IoT Enterprise ham kiradi). Boshqa nashrda o’rnatuvchi to’xtaydi.
5. O’qituvchi kompyuteri: istalgan Windows 10 yoki 11 x64. Nashr talabi yo’q.
6. Sessiya ishlari (dars, kuzatish, qulflash) LAN va internet orqali ishlaydi. Doimiy sozlamani o’zgartiradigan ishlar faqat LAN orqali ishlaydi.
7. Tuzilma: tashkilot, uning ichida xonalar, xonalarga biriktirilgan o’qituvchilar. Bir xonani bir vaqtda bitta o’qituvchi boshqaradi, qolganlarga xona “band” ko’rinadi.
8. Sozlamalar ikki qatlamli: asosiy qatlam (admin, doimiy) va dars qatlami (o’qituvchi, dars tugashi bilan o’chadi).
9. Internet orqali faqat oldindan saqlangan shablon yoqiladi. Yangi qoida faqat LAN’da yoziladi.
10. Rol alohida dastur emas, ruxsatnomadagi huquq. Bitta odam ham admin, ham o’qituvchi bo’la oladi.
11. Masofaviy darsda o’quvchilar maktab kompyuterida o’tiradi. Uy kompyuterlari qo’llab-quvvatlanmaydi.
12. Ekran uzatish plitkali JPEG bilan bajariladi (E.6). Video kodek ishlatilmaydi.
13. Kengaytma, blok sahifasi va sahifa hisoboti faqat Google Chrome va Microsoft Edge’da ishlaydi. Boshqa brauzerlarda faqat DNS darajasidagi blok ishlaydi. Ular uchun faqat rejada aniq yozilgan ikki ish bajariladi: Firefox’ning shifrlangan DNS’ini va maxfiy rejimini o’chiradigan siyosat qiymatlari (2.4 va 5.5) hamda taqiqlangan dasturlar ro’yxati (5.6).
14. Faqat asosiy monitor olinadi va ko’rsatiladi.
15. O’quvchilar bitta umumiy oddiy (admin bo’lmagan) Windows akkauntida ishlaydi. Akkaunt parolli va avtologon bilan sozlangan. Bu akkauntni Linor yaratmaydi, uni o’rnatishdan oldin odam yaratadi.

### B.2 Nomlar

| Narsa | Qiymat |
| --- | --- |
| Mahsulot | `Linor` |
| O’qituvchi ilovasi | `Linor Teacher`, fayl `linor-teacher.exe`, Tauri identifier `uz.linor.teacher` |
| O’quvchi to’plami | `Linor Student` |
| Windows service | nomi `LinorAgent`, ko’rinadigan nomi `Linor Student Agent`, fayl `linor-launcher.exe`, akkaunt LocalSystem |
| Agent yadrosi | `linor-agent.exe` (launcher ishga tushiradi, SYSTEM, 0-sessiya) |
| Helper | `linor-helper.exe` (SYSTEM tokeni, faol foydalanuvchi sessiyasi) |
| O’quvchi UI | `linor-student-ui.exe` (foydalanuvchi tokeni, Tauri), identifier `uz.linor.student` |
| Native messaging host | `linor-nmh.exe`, host nomi `uz.linor.guard` |
| O’rnatuvchi | `linor-student-setup.exe` |
| Kengaytma | `Linor Guard` |
| Rele | rasmiy `iroh-relay` dasturi, joylashtirish nomi `Linor Relay` |
| Rejalashtirilgan vazifalar | `LinorWatchdog`, `LinorMaintenance` |
| Qulflash desktopi | `LinorLock` |
| To’xtatish hodisasi | `Global\LinorAgentStop` |

### B.3 Yo’llar

**O’quvchi kompyuteri.** `INSTALL_DIR` = `C:\Program Files\Linor\Student`: unda faqat `linor-launcher.exe` va `linor-student-setup.exe` turadi. `DATA_DIR` = `C:\ProgramData\Linor\Student`: bu papka UWF fayl istisnosi bo’ladi.

| Yo’l (`DATA_DIR` ichida) | Mazmuni |
| --- | --- |
| `bin\<versiya>\` | `linor-agent.exe`, `linor-helper.exe`, `linor-student-ui.exe`, `linor-nmh.exe` |
| `current.txt`, `previous.txt` | faol va oldingi versiya, bitta qator, masalan `0.1.0` |
| `state\identity.key` | agent maxfiy kaliti: 64 ta hex belgi |
| `state\room.json` | xona hujjati (D.3) |
| `state\membership.json` | a’zolik hujjati (D.3) |
| `state\policy_base.json` | asosiy siyosat (F.1) |
| `state\policy_lesson.json` | joriy dars qatlami (F.2) |
| `state\templates\<id>.json` | saqlangan shablonlar |
| `state\roster.json` | o’quvchilar ro’yxati (Phase 7) |
| `state\lists\<nom>.fst` | kategoriya ro’yxatlari (Phase 5) |
| `state\upstream_dns.json` | asl DNS serverlar |
| `state\counters.json` | hisoblagichlar: `thaw_boots_left`, `maint_state` |
| `db\linor.sqlite` | agent bazasi (F.5) |
| `logs\` | log fayllari |
| `updates\` | yangilanish paketlari |
| `tmp\` | vaqtinchalik fayllar |

- **ACL:** `DATA_DIR` uchun meros o’chiriladi. SYSTEM (`S-1-5-18`) va Administrators (`S-1-5-32-544`) to’liq huquq oladi, boshqalarga hech narsa berilmaydi. Faqat `bin\` papkasiga Users (`S-1-5-32-545`) uchun o’qish va bajarish huquqi qo’shiladi.
- **Atomik yozish:** `state\` ichidagi har fayl avval shu papkadagi `<nom>.tmp` fayliga yoziladi, keyin `rename` qilinadi.
- **Registry:** `HKLM\SOFTWARE\Linor\Student` kaliti, qiymatlar `InstallDir`, `DataDir`, `LauncherVersion` (hammasi REG\_SZ).

| Named pipe | Kim ulanadi | SDDL |
| --- | --- | --- |
| `\\.\pipe\linor-helper` | helper | `D:P(A;;GA;;;SY)` |
| `\\.\pipe\linor-ui` | o’quvchi UI | `D:P(A;;GA;;;SY)(A;;0x12018b;;;IU)` |
| `\\.\pipe\linor-nmh` | native messaging host | `D:P(A;;GA;;;SY)(A;;0x12018b;;;IU)` |

**Pipe qoidalari.** Jadvaldagi nom old qism; to’liq nom `<old qism>-<32 ta hex belgi>` bo’lib, tasodifiy qismini agent har ishga tushganda yangidan yaratadi (oldindan ma’lum nomni o’quvchi egallab olmasligi uchun). Helper va UI to’liq nomni ishga tushirilganda `--pipe` argumenti orqali oladi; `linor-nmh.exe` uni o’z papkasidagi `nmh-pipe.txt` faylidan o’qiydi (faylni agent yozadi). Agent har nomda doim kamida bitta tinglovchi nusxa ushlab turadi. Mijoz ulangach server jarayoni 0-sessiyada ekanini tekshiradi. `IU` uchun huquq `GRGW` emas, `0x12018b` (`FILE_GENERIC_READ | FILE_WRITE_DATA | FILE_WRITE_ATTRIBUTES`): pipe uchun `GENERIC_WRITE` tarkibidagi `FILE_APPEND_DATA` `FILE_CREATE_PIPE_INSTANCE` bilan bir xil bit, ya’ni `GW` o’quvchiga shu nomda o’z server nusxasini ochishga ruxsat berardi. Shu sababli mijozlar ham pipe’ni `GENERIC_WRITE` bilan emas, aynan `0x12018b` huquqi bilan ochadi. Batafsil qoidalar 1.5 da.

**O’qituvchi kompyuteri.** `TEACHER_DIR` = `%APPDATA%\Linor\Teacher`. Ichida: `teacher.sqlite` (F.9), `teacher_key.bin` (DPAPI bilan himoyalangan), `org_key.json` (parol bilan shifrlangan), `lists\`, `logs\`. Yig’ilgan fayllar `%USERPROFILE%\Documents\Linor\` papkasiga tushadi.

### B.4 Portlar va tarmoq nomlari

| Nom | Qiymat | Izoh |
| --- | --- | --- |
| `PORT_LAN` | UDP 47801 | agentning LAN endpoint’i |
| `PORT_NET` | UDP 47800 | agentning internet endpoint’i (Phase 6) |
| `PORT_DISCOVERY` | UDP 47802 | LAN’da topish |
| DNS proksi | `127.0.0.1:53` va `[::1]:53`, UDP va TCP | Phase 2 |
| DNS upstream manba portlari | 53000–53015 | Phase 5, firewall qoidasi uchun |
| ALPN | `linor/session/1`, `linor/admin/1`, `linor/peer/1` | E bo’lim |
| Firewall qoidalari nomlari | `Linor LAN`, `Linor Discovery`, `Linor Net`, `Linor Block DoT`, `Linor Block DNS` | aynan shu nomlar |

### B.5 Vaqt va hajm chegaralari

| Konstanta | Qiymat |
| --- | --- |
| `DISCOVERY_INTERVAL_MS` | 5000 |
| `AGENT_OFFLINE_AFTER_MS` | 15000 |
| `STATUS_POLL_MS` | 5000 |
| `RPC_TIMEOUT_MS` | 10000 |
| `LESSON_TTL_MS` | 120000 |
| `LESSON_RENEW_MS` | 30000 |
| `LESSON_LAYER_MAX_MS` | 28800000 (8 soat) |
| `PERMIT_SKEW_MS` | 86400000 (24 soat) |
| `THUMB_DEFAULT_INTERVAL_MS` | 1000 |
| `FULL_FRAME_EVERY_MS` | 10000 |
| `LOG_SYNC_INTERVAL_MS` | 60000 |
| `ENSURE_STATE_INTERVAL_MS` | 600000 |
| `MAX_JSON_FRAME` | 1048576 bayt |
| `MAX_BIN_FRAME` | 8388608 bayt |
| `TILE_SIZE` | 128 piksel |

### B.6 Kriptografiya

- **Imzo:** Ed25519 (`ed25519-dalek`). Har kalit 32 baytli seed’dan olinadi. Shu seed iroh `SecretKey` uchun ham ishlatiladi, shuning uchun qurilmaning iroh `EndpointId`si uning ochiq kalitiga teng.
- **Xesh:** SHA-256 (`sha2`).
- **Parol:** Argon2id (`argon2`): xotira 65536 KiB, takror 3, parallellik 1, tuz 16 bayt.
- **PIN:** Argon2id: xotira 19456 KiB, takror 2, parallellik 1, tuz 16 bayt.
- **Simmetrik shifr:** XChaCha20-Poly1305 (`chacha20poly1305`), nonce 24 bayt tasodifiy.
- **Windows DPAPI:** `CryptProtectData`, joriy foydalanuvchi doirasi. O’qituvchi kaliti uchun.
- **Tasodifiy sonlar:** `rand::rngs::OsRng`.
- **Kodlash:** kalit va imzo kichik harfli hex, ikkilik yuk standart base64 (padding bilan).
- **`RELEASE_PK`:** yangilanish paketlarini tekshiradigan ochiq kalit. `consts.rs` da hex satr bo’lib turadi, Phase 3.1 da yaratiladi.

### B.7 Kutubxonalar

| Soha | Kutubxonalar |
| --- | --- |
| Rust, umumiy | `tokio`, `futures-util`, `bytes`, `serde`, `serde_json`, `thiserror`, `anyhow`, `tracing`, `tracing-subscriber`, `tracing-appender`, `uuid`, `hex`, `base64`, `sha2`, `rand`, `semver`, `clap` |
| Rust, kriptografiya | `ed25519-dalek`, `argon2`, `chacha20poly1305` |
| Rust, tarmoq | `iroh` 1.x (`tls-ring` xususiyati bilan), `hickory-proto`, `idna`, `xxhash-rust` |
| Rust, ma’lumot va fayl | `rusqlite` (`bundled` xususiyati bilan), `fst`, `zip`, `ts-rs`, `rust_xlsxwriter` |
| Rust, tasvir | `image`, `fast_image_resize` |
| Rust, Windows | `windows`, `windows-service` |
| Tauri | `tauri` 2.x, `tauri-build`, `tauri-plugin-single-instance`, `tauri-plugin-dialog`; JavaScript tomonida `@tauri-apps/api`, `@tauri-apps/plugin-dialog`, `@tauri-apps/cli` |
| Frontend | `react`, `react-dom`, `zustand`, `i18next`, `react-i18next`, `recharts`, `tailwindcss` |
| Frontend, ishlab chiqish | `typescript`, `vite`, `@vitejs/plugin-react`, `@tailwindcss/vite`, `eslint`, `typescript-eslint`, `vitest`, `jsdom`, `@testing-library/react`, `@testing-library/jest-dom`, `esbuild`, `@types/react`, `@types/react-dom`, `@types/chrome`, `@types/node` |

Jadvaldagi kutubxona unga muhtoj istalgan crate yoki paketda ishlatilishi mumkin (C.2 dagi bog’liqlik qoidalari saqlanadi); jadval kutubxonani bitta crate’ga bog’lamaydi. Jadvaldagi kutubxonaning o’zi talab qiladigan bilvosita bog’liqliklar va uning rasmiy tur paketi (`@types/<nom>`) alohida ruxsat so’ramaydi. Jadvalda yo’q boshqa kutubxona qo’shilmaydi; zarurat tug’ilsa, A.3 ning 2-bandi bo’yicha to’siq yoziladi.

### B.8 Tillar

Til kodlari: `uz-Latn` (manba til), `uz-Cyrl`, `kaa`, `ru`. Phase 1–7 da faqat `uz-Latn` to’ldiriladi, qolgan uchta fayl xuddi shu kalitlar va `uz-Latn` matni bilan nusxa bo’lib turadi. To’liq tarjima Phase 8 da bajariladi.

## C. Repozitoriy tuzilmasi va vositalar

Butun kod bitta `linor` repozitoriysida turadi: Rust workspace, pnpm workspace va brauzer kengaytmasi.

### C.1 Papkalar

```text
linor/
  Cargo.toml                # Rust workspace
  rust-toolchain.toml       # channel = "stable"
  package.json              # pnpm workspace root
  pnpm-workspace.yaml
  crates/
    linor-core/             # consts, types, signed docs, policy engine, protocol types
    linor-net/              # iroh endpoints, framing, RPC, discovery, tile codec
    linor-win/              # Windows-only helpers (the only crate with unsafe)
    linor-store/            # agent SQLite schema and queries
  apps/
    student/
      launcher/             # linor-launcher.exe (Windows service entry)
      agent/                # linor-agent.exe
      helper/               # linor-helper.exe
      ui/                   # linor-student-ui.exe (Tauri: src-tauri/ + src/)
      nmh/                  # linor-nmh.exe
      setup/                # linor-student-setup.exe
    teacher/                # linor-teacher.exe (Tauri: src-tauri/ + src/)
  packages/
    proto-ts/               # TypeScript types generated from linor-core
    ui-kit/                 # shared React components and i18n setup
  extension/                # Linor Guard (Manifest V3)
  locales/                  # uz-Latn.json, uz-Cyrl.json, kaa.json, ru.json
  lists/builtin/            # ai.txt, games.txt
  deploy/relay/             # relay config (Phase 6)
  scripts/                  # check.ps1 and helper scripts
  spikes/                   # Phase 0 experiments, not part of the workspace
  xtask/                    # build and packaging tasks
  docs/                     # PLAN.md, DECISIONS.md, BLOCKERS.md, TESTLOG.md
```

### C.2 Bog’liqlik qoidalari

1. `linor-core` hech qaysi ichki crate’ga bog’lanmaydi va Windows API ishlatmaydi. Uning testlari istalgan OS’da o’tishi kerak.
2. `linor-net` va `linor-store` faqat `linor-core`ga bog’lanadi.
3. `linor-win` faqat `linor-core`ga bog’lanadi. Butun crate `#![cfg(windows)]` ostida.
4. `apps/` ichidagi dasturlar istalgan ichki crate’ni ishlata oladi. Ichki crate’lar `apps/`ga bog’lanmaydi.
5. Ikkala Tauri ilovasining frontend’i `packages/proto-ts` va `packages/ui-kit`dan foydalanadi. Protokol turlari qo’lda yozilmaydi, faqat generatsiya qilinadi.

### C.3 Vositalar (ishlab chiqish kompyuteri)

| Vosita | Talab | Tekshirish |
| --- | --- | --- |
| Git | istalgan yangi versiya | `git --version` |
| Rust | stable, target `x86_64-pc-windows-msvc` | `rustc --version` |
| Visual Studio Build Tools 2022 | “Desktop development with C++” to’plami | `cargo build` xatosiz ishlaydi |
| Node.js | joriy LTS | `node --version` |
| pnpm | `corepack enable` orqali | `pnpm --version` |
| Tauri CLI | 2.x, `cargo install tauri-cli --locked` | `cargo tauri --version` |
| WebView2 Runtime | Windows 11 da o’rnatilgan | tekshirish shart emas |
| PowerShell | 5.1 (Windows tarkibidagi) | `$PSVersionTable.PSVersion` |

### C.4 xtask buyruqlari

| Buyruq | Nima qiladi | Qaysi Stage’da yaratiladi |
| --- | --- | --- |
| `cargo xtask gen-ts` | `linor-core` turlaridan `packages/proto-ts/src/` ga TypeScript generatsiya qiladi | 1.1 |
| `cargo xtask package-student` | release build, `dist/student/payload.zip`, keyin `dist/student/linor-student-setup.exe` | 1.7 |
| `cargo xtask package-teacher` | `apps/teacher` uchun `cargo tauri build` | 1.8 |
| `cargo xtask package-update --key <fayl>` | `.lnrpkg` paketi va uning imzosi | 3.1 |
| `cargo xtask build-lists` | matnli domen ro’yxatidan `.fst` fayl | 5.4 |
| `cargo xtask set-version <x.y.z>` | versiyani hamma joyda bir xil qiladi | 1.7 |
| `cargo xtask translit` | `uz-Latn.json`dan `uz-Cyrl.json` yasaydi | 8.8 |

### C.5 Versiyalash

1. Versiya bitta: ildiz `Cargo.toml`dagi `[workspace.package] version`. Har crate `version.workspace = true` yozadi.
2. Tauri konfiguratsiyalari va kengaytma `manifest.json`idagi versiya `cargo xtask set-version` bilan tenglashtiriladi.
3. Phase tugaganda versiya oshadi: Phase 1 dan keyin `0.1.0`, Phase 2 dan keyin `0.2.0` va hokazo, Phase 8 dan keyin `1.0.0`.

### C.6 Sinov muhiti

1. Ikkita virtual mashina: `LINOR-S1` va `LINOR-S2`, Windows 11 Enterprise (sinov nusxasi yetadi).
2. Tarmoq rejimi: bridged, ya’ni VM’lar ishlab chiqish kompyuteri bilan bitta LAN’da turadi.
3. Har VM’da ikkita akkaunt: `Admin` (administrator, parolli) va `Student` (oddiy, parolli, avtologon).
4. Snapshot nomlari: `clean` (toza Windows va akkauntlar), keyin har Phase oxirida `p<raqam>-ok`.

## D. Kalitlar, imzolangan hujjatlar va ishonch zanjiri

Ishonchning ildizi tashkilot kaliti: agent faqat shu kalit imzolagan ruxsatnomaga ega ulanishdan buyruq oladi.

### D.1 Kalitlar

| Kalit | Egasi | Saqlanadigan joy | Vazifasi |
| --- | --- | --- | --- |
| `org_sk`, `org_pk` | tashkilot (admin) | `TEACHER_DIR\org_key.json`, Boshqaruv paroli bilan shifrlangan | ruxsatnoma, xona, a’zolik va siyosatni imzolaydi |
| `teacher_sk`, `teacher_pk` | har o’qituvchi ilovasi | `TEACHER_DIR\teacher_key.bin`, DPAPI | o’qituvchining iroh identifikatori; shablon va grantni imzolaydi |
| `agent_sk`, `agent_pk` | har o’quvchi kompyuteri | `DATA_DIR\state\identity.key` | agentning iroh identifikatori |
| `release_sk`, `RELEASE_PK` | dastur egasi | `release_sk` faqat egasining oflayn faylida, `RELEASE_PK` kodda | yangilanish paketlarini imzolaydi |

1. Har kalit 32 baytli tasodifiy seed. Fayldagi ko’rinishi 64 ta hex belgi.
2. `agent_sk` agent birinchi marta ishga tushganda yaratiladi, o’rnatuvchi uni yaratmaydi. Shuning uchun disk agent birinchi ishga tushishidan oldin klonlansa, har kompyuter o’z kalitini oladi.
3. `org_sk` xotirada faqat Boshqaruv bo’limi ochiq paytda turadi va oxirgi foydalanishdan 5 daqiqa o’tgach tozalanadi.

### D.2 Imzolangan hujjat (`SignedDoc`)

```json
{
  "v": 1,
  "kind": "permit",
  "payload_b64": "<base64 of the UTF-8 JSON payload bytes>",
  "signer": "<hex public key, 64 chars>",
  "sig": "<hex Ed25519 signature, 128 chars>",
  "chain": []
}
```

1. Imzolanadigan baytlar: ASCII `linor-doc-v1`, keyin bitta `\n` bayti, keyin `kind` satri, keyin yana bitta `\n` bayti, keyin payload baytlari (base64 dan ochilgan holda).
2. `kind` qiymatlari: `room`, `permit`, `membership`, `policy_base`, `template`, `roster`, `grant`, `update_manifest`, `revocations`.
3. `chain` 0 yoki 1 ta `SignedDoc`dan iborat, uning `kind`i `permit`. U imzolovchi tashkilot kaliti bo’lmaganda uning huquqini isbotlaydi.
4. Tekshirishda payload qayta serializatsiya qilinmaydi. Imzo aynan `payload_b64`dan ochilgan baytlar ustida tekshiriladi.
5. Payload ichidagi noma’lum maydonlar e’tiborga olinmaydi. `v` 1 dan farq qilsa, hujjat rad etiladi.

### D.3 Hujjat turlari

| `kind` | Payload maydonlari | Kim imzolaydi |
| --- | --- | --- |
| `room` | `org_pk`, `org_name`, `room_id`, `room_name`, `relay_url` (satr yoki `null`), `created_ms` | `org_sk` |
| `permit` | `serial` (UUID), `holder_pk`, `holder_name`, `roles` (`"teacher"`, `"admin"`), `rooms` (xona id’lari yoki `["*"]`), `not_before_ms`, `not_after_ms` | `org_sk` |
| `membership` | `room_id`, `agent_pk`, `pc_name`, `approved_ms` | admin |
| `policy_base` | F.1 | admin |
| `template` | `template_id`, `name`, `owner_pk`, `layer` (F.2) | egasi o’qituvchi, `chain` = uning ruxsatnomasi |
| `roster` | F.7 | admin |
| `grant` | `demo_id`, `room_id`, `distributor_pk`, `not_after_ms` | dars egasi o’qituvchi, `chain` = uning ruxsatnomasi |
| `update_manifest` | F.8 | `release_sk` |
| `revocations` | `serial` (u64), `issued_ms`, `revoked` (bekor qilingan ruxsatnomalarning `serial`lari, ko’pi bilan 2000 ta) | faqat `org_sk` (D.8) |

**Admin imzosi.** Hujjat admin imzosiga ega, agar quyidagi ikki shartdan biri bajarilsa:

1. `signer` tashkilotning `org_pk`siga teng va imzo to’g’ri.
2. Imzo to’g’ri va `chain[0]` haqiqiy ruxsatnoma: uni `org_pk` imzolagan, `holder_pk` hujjatning `signer`iga teng, `roles` ichida `admin` bor, muddati o’tmagan, `serial` bekor qilinganlar ro’yxatida yo’q.

**O’qituvchi imzosi.** Xuddi 2-shart, faqat `roles` ichida `teacher` bo’lishi yetadi.

### D.4 Ruxsatnomani tekshirish (`verify_permit`)

Kirish: `doc`, `org_pk`, `peer_pk`, `room_id`, `now_ms`, `revoked` (serial’lar ro’yxati). Qadamlar aynan shu tartibda bajariladi, birinchi o’tmagan qadam o’z xato kodini qaytaradi.

1. `doc.kind` `permit`ga teng. Aks holda `bad_kind`.
2. `doc.signer` `org_pk`ga teng. Aks holda `wrong_signer`.
3. Imzo to’g’ri. Aks holda `bad_signature`.
4. `payload.holder_pk` `peer_pk`ga teng. Aks holda `holder_mismatch`.
5. `payload.serial` `revoked` ichida yo’q. Aks holda `revoked`.
6. `payload.rooms` ichida `"*"` yoki `room_id` bor. Aks holda `room_denied`.
7. Vaqt: `now_ms + PERMIT_SKEW_MS >= not_before_ms` va `now_ms - PERMIT_SKEW_MS <= not_after_ms`. Aks holda `expired`.
8. 7-qadamdan istisno: `now_ms < BUILD_TIME_MS` bo’lsa, kompyuter soati aniq noto’g’ri (masalan BIOS batareyasi tugagan). Bu holda `not_before_ms` tekshirilmaydi, `not_after_ms` esa `BUILD_TIME_MS` bilan solishtiriladi: `BUILD_TIME_MS - PERMIT_SKEW_MS > not_after_ms` bo’lsa `expired`. Logga `clock_invalid` yoziladi. `BUILD_TIME_MS` kompilyatsiya vaqtida `build.rs` orqali beriladi. Oqibati: soati noto’g’ri kompyuterda muddati agent yig’ilgan kundan keyin tugagan ruxsatnoma qabul qilinadi; bunday ruxsatnomani ishonchli to’xtatish yo’li uni bekor qilish (`revoked`).

### D.5 Agent holatlari

| Holat | Sharti | Nimani qabul qiladi |
| --- | --- | --- |
| `unpaired` | `room.json` yo’q | iroh endpoint ochilmaydi; faqat topish so’roviga `unpaired` deb javob beradi |
| `pending` | `room.json` bor, `membership.json` yo’q | `hello`, `status.get` va admin `membership.put` |
| `active` | ikkala fayl bor | E.5 dagi barcha buyruqlar |

Agent `org_pk`ni faqat `room.json`dan oladi. Tarmoqdan kelgan hech bir ma’lumot uni almashtira olmaydi.

### D.6 Ulanishni qabul qilish tartibi (agent)

1. Ulanish kelganda `peer_pk` ulanishning masofaviy `EndpointId`siga teng deb olinadi.
2. Birinchi oqimdagi birinchi so’rov `hello` bo’lishi shart. Boshqa so’rov kelsa, `unauthorized` qaytariladi va ulanish yopiladi.
3. `hello.args.permit` D.4 bo’yicha tekshiriladi. `org_pk` va `room_id` `room.json`dan, `revoked` D.8 dagi to’plamdan olinadi.
4. `linor/admin/1` ALPN’ida qo’shimcha shart: `roles` ichida `admin` bo’lishi kerak. Aks holda `forbidden`.
5. Tekshiruv o’tsa, kontekst saqlanadi: `ConnCtx { peer_pk, holder_name, roles, serial, via }`. `via` qiymati `Lan` yoki `Net`: ulanishni qaysi endpoint qabul qilganiga qarab belgilanadi.
6. `hello` 3 soniya ichida kelmasa, ulanish yopiladi.
7. Bitta `peer_pk`dan bir daqiqada 10 tadan ortiq muvaffaqiyatsiz `hello` kelsa, shu `peer_pk` 5 daqiqa davomida darhol rad etiladi.
8. Har 60 soniyada ochiq ulanishlar `revoked` ro’yxati bilan solishtiriladi. Bekor qilingan ruxsatnomali ulanish yopiladi.

### D.7 O’qituvchi tomonidagi kalit fayllari

1. `teacher_key.bin`: 32 baytli seed `CryptProtectData` bilan o’raladi, qo’shimcha entropiya ASCII `linor-teacher-key-v1`. Fayl parolsiz ochiladi.
2. `org_key.json` formati quyida. AEAD uchun qo’shimcha ma’lumot (associated data): ASCII `linor-org-key-v1`.
3. Boshqaruv paroli kamida 8 belgi. Noto’g’ri parolda xato kodi `wrong_password`. Ketma-ket 5 ta xatodan keyin 60 soniya kutish majburiy.
4. Zaxira fayli `linor-org-backup.lnrkey`: JSON `{ "v": 1, "org_name": "...", "org_key": <org_key.json mazmuni> }`.

```json
{
  "v": 1,
  "org_pk": "<hex>",
  "kdf": { "alg": "argon2id", "m_kib": 65536, "t": 3, "p": 1, "salt": "<hex, 16 bytes>" },
  "aead": "xchacha20poly1305",
  "nonce": "<hex, 24 bytes>",
  "ct": "<hex ciphertext of the 32-byte org seed>"
}
```

### D.8 Serial va bekor qilish qoidalari

1. Serial qoidasi asosiy siyosat va o’quvchilar ro’yxati uchun bir xil. `serial` 1 dan 9 007 199 254 740 991 (2^53 − 1) gacha butun son; undan katta qiymat `bad_request`. Tashkilot kaliti imzolagan hujjat (`signer` = `org_pk`): `serial` saqlanganidan katta bo’lishi kifoya. Yordamchi admin imzolagan hujjat (`chain` orqali): agentda shu turdagi hujjat saqlangan bo’lsa, `serial` saqlanganidan katta va saqlangan qiymat + `SERIAL_JUMP_MAX` (1000) dan oshmasligi shart; hujjat saqlanmagan bo’lsa (yangi yoki qayta o’rnatilgan agent), `serial` `SERIAL_FIRST_MAX` (1 000 000) dan oshmasligi shart. Kichik yoki teng `serial` uchun `conflict` qaytariladi va xatoga `stored_serial` maydoni qo’shiladi (agentda saqlangan qiymat); chegaradan katta `serial` uchun `bad_request` (`msg` = `serial_jump`). Shu tufayli yangi kompyuter xonaning joriy hujjatini yordamchi admindan ham qabul qiladi, yordamchi admin esa serialni tashkilot kaliti o’ta olmaydigan qiymatga sura olmaydi. Uzoq vaqt oflayn bo’lgan kompyuterda farq 1000 dan oshib ketgan bo’lsa, hujjatni tashkilot kaliti bilan qayta nashr qilish kerak; ilova buni `serial_jump` javobidan bilib ogohlantiradi (2.7 ning 7-pointi). Ikkala konstanta `consts.rs`da turadi.
2. Bekor qilish ro’yxati alohida hujjatda keladi: `SignedDoc`, turi `revocations` (D.2). Uni faqat tashkilot kaliti imzolaydi (`signer` = `org_pk`); yordamchi admin imzolagan bunday hujjat `forbidden` bilan rad etiladi. Agent uni `revocations.put` bilan qabul qiladi (2.2) va elementlarini `state\revoked.json` faylidagi to’plamga qo’shadi. To’plam faqat o’sadi: keyingi hujjatda tushirib qoldirilgan `serial` to’plamdan chiqmaydi. Agent oxirgi qabul qilingan hujjatning o’zini ham saqlaydi va `revocations.get` bilan qaytaradi. Ikkala buyruq `linor/session/1`da turadi, istalgan rolga ochiq va faqat LAN’da ishlaydi (E.5): hujjatni uni chiqargan ilovagina emas, har qanday o’qituvchi yoki admin ilovasi bir kompyuterdan olib boshqasiga yetkazadi (8.2 ning 2-pointi). Bu xavfsiz, chunki agent yuboruvchiga emas, faqat hujjatdagi tashkilot kaliti imzosiga ishonadi. Asosiy siyosatda bekor qilish ro’yxati yo’q, shuning uchun yordamchi admin to’plamga element qo’sha olmaydi ham, undan chiqara olmaydi ham, siyosat nashri esa bekor qilishni kechiktira olmaydi. D.4 va D.6 dagi `revoked` shu to’plamni bildiradi. Bitta hujjatda ko’pi bilan 2000 element bo’ladi. To’plam 5000 elementdan oshsa, eng avval qo’shilganlari chiqariladi; to’plamni faqat tashkilot kaliti to’ldira olgani uchun bu chegaradan begona foydalana olmaydi. `agent.unpair` va `prepare-image` bu faylni o’chirmaydi.
3. Bekor qilingan ruxsatnoma qayta tiklanmaydi: o’sha odamga yangi `serial` bilan yangi ruxsatnoma beriladi. Tashkilot egasining o’z ruxsatnomasi bekor qilingan bo’lib qolsa, u tashkilot kaliti bilan o’ziga yangisini chiqaradi (8.2).

## E. Tarmoq protokoli va xabarlar katalogi

O'qituvchi ilovasi agentga iroh orqali ulanadi. Har buyruq alohida ikki tomonlama oqimda, uzunlik prefiksli JSON bo'lib yuboriladi.

### E.1 Endpoint'lar

| Endpoint | Sozlamasi | Qabul qiladigan ALPN | Qachon |
| --- | --- | --- | --- |
| Agent `ep_lan` | preset `Minimal`, kalit `agent_sk`, `RelayMode::Disabled`, `clear_ip_transports()`, `bind_addr("0.0.0.0:47801")` | `linor/session/1`, `linor/admin/1`, Phase 6 dan `linor/peer/1` | Phase 1 |
| O'qituvchi `ep_lan` | xuddi shunday, kalit `teacher_sk`, `bind_addr("0.0.0.0:0")` | hech narsa (faqat mijoz) | Phase 1 |
| Agent `ep_net` | preset `Minimal`, kalit `agent_sk`, `RelayMode::Custom` (xona hujjatidagi bitta `relay_url`), `bind_addr("0.0.0.0:47800")` | faqat `linor/session/1` | Phase 6 |
| O'qituvchi `ep_net` | xuddi shunday, kalit `teacher_sk`, `bind_addr("0.0.0.0:0")` | hech narsa | Phase 6 |

1. Hech bir endpoint'ga manzil qidirish xizmati (DNS, pkarr, mDNS) qo'shilmaydi. Manzil har doim aniq beriladi.
2. LAN manzili: `EndpointAddr::new(agent_pk).with_ip_addr(<ip>:47801)`. Internet manzili: `EndpointAddr::new(agent_pk).with_relay_url(<relay_url>)`.
3. `linor/admin/1` hech qachon `ep_net`ga ro'yxatdan o'tkazilmaydi. "Faqat LAN" qoidasi aynan shu bilan ta'minlanadi.
4. `via` qiymati: ulanishni `ep_lan` qabul qilgan bo'lsa `Lan`, `ep_net` qabul qilgan bo'lsa `Net`.
5. O'qituvchi ilovasi har agent uchun avval LAN yo'lini tanlaydi. Agent oxirgi `AGENT_OFFLINE_AFTER_MS` ichida topish javobini bergan bo'lsa, LAN ishlatiladi. Aks holda, Phase 6 dan boshlab, `ep_net` ishlatiladi.
6. Agent bir vaqtda ko'pi bilan 16 ta ulanishni ushlab turadi. 17-ulanish `busy` xatosi bilan rad etiladi.

### E.2 LAN'da topish (UDP 47802)

Har xabar bitta UDP datagrammadagi UTF-8 JSON, hajmi 1200 baytdan oshmaydi.

```json
{"t":"linor-probe","v":1,"nonce":"<16 hex chars>","org":"<first 16 hex chars of sha256(org_pk bytes)>"}
```

```json
{"t":"linor-here","v":1,"nonce":"<same nonce>","agent_pk":"<hex>","lan_port":47801,"state":"active","room_id":"<uuid or null>","pc_name":"LINOR-S1","ver":"0.1.0","kept":{"policy":3,"roster":1,"revocations":0,"lists_missing":[]},"ip":"192.168.1.20","sig":"<hex>"}
```

1. O'qituvchi ilovasi ochiq turganda har `DISCOVERY_INTERVAL_MS`da `linor-probe` yuboradi: `255.255.255.255:47802` ga, har faol IPv4 interfeysning yo'naltirilgan broadcast manziliga (masalan `192.168.1.255:47802`) va bazada saqlangan har agentning oxirgi IP manziliga. Admin xona uchun qo’lda kiritgan manzil oraliqlari (1.9; bitta xonaga ko’pi bilan 1024 ta manzil) har siklda emas, sekinroq supuriladi: tanlangan xonaning oraliqlari har 60 soniyada (`SCAN_SWEEP_MS`), qolgan xonalarniki har 300 soniyada (`SCAN_SWEEP_IDLE_MS`) bir marta. Bitta supurishdagi paketlar shu davrga teng taqsimlab yuboriladi (hammasi birdan emas); bazada bor IP’lar tashlab ketiladi, chunki ular har siklda so’raladi. “Kompyuterlar” varag’idagi “Qidirish” tugmasi tanlangan xonani darhol bir marta supuradi (paketlar orasida 10 ms). Ikkala konstanta `consts.rs`ga qo’shiladi.
2. Agent UDP `0.0.0.0:47802` ni tinglaydi va `linor-here` bilan yuboruvchining manziliga javob beradi.
3. Agent faqat ikki holda javob beradi: holati `unpaired` bo'lsa, yoki probe'dagi `org` uning `org_pk` xeshiga mos kelsa. Boshqa hollarda jim turadi.
4. Agent bitta manba manzilga (IP va port) sekundiga 5 tadan ortiq javob bermaydi.
5. O'qituvchi javobdagi `nonce` oxirgi 3 ta yuborilgan nonce'dan biri ekanini tekshiradi. Mos kelmasa, javob tashlab yuboriladi.
6. Javob `agent_pk` kaliti bilan imzolanadi (`sig`); imzolanadigan matnda agentning o'z IP manzili ham bor. Imzo noto'g'ri bo'lsa yoki `ip` datagrammaning manbasiga teng bo'lmasa, javob tashlab yuboriladi.
7. `state` faqat kompyuterning o'z so'zi. Yangi kompyuter har doim `pending` bo'lib qo'shiladi. U `active` desa, ilova unga ulanadi va `hello` javobidagi `membership` hujjatini tekshiradi: tashkilot kaliti yoki shu xona admini imzolagan, shu kalit va shu xona uchun bo'lsagina qator `active` bo'ladi.
8. `kept` — kompyuterda turgan hujjatlarning serial raqamlari. Ilova o'zidagi "yuborilgan" belgisini shunga moslaydi, shuning uchun hujjatini yo'qotgan kompyuter uni qayta oladi.

### E.3 Freyming va RPC

1. Har so'rov yangi ikki tomonlama oqimda yuboriladi.
2. JSON freym: 4 bayt uzunlik (u32, big-endian), keyin UTF-8 JSON. Uzunlik `MAX_JSON_FRAME`dan oshsa, ulanish yopiladi.
3. Ikkilik freym: 4 bayt uzunlik (u32, big-endian), keyin baytlar. Chegara `MAX_BIN_FRAME`.
4. So'rov: `{"id":"<uuid>","op":"<nom>","args":{...}}`.
5. Muvaffaqiyatli javob: `{"id":"<o'sha id>","ok":true,"data":{...}}`.
6. Xato javob: `{"id":"<o'sha id>","ok":false,"err":{"code":"<kod>","msg":"<inglizcha matn>"}}`.
7. **Oddiy** buyruq: bitta so'rov, bitta javob, keyin oqim yopiladi. Vaqt chegarasi `RPC_TIMEOUT_MS`.
8. **Oqim** buyrug'i: javobdan keyin server hodisa freymlarini yuboradi: `{"ev":"<nom>","data":{...}}`. Ba'zi hodisalardan keyin ikkilik freymlar keladi. Mijoz oqimni yopsa, server ishni to'xtatadi.
9. **Yuklash** buyrug'i: so'rovdan keyin mijoz ikkilik freymlar yuboradi va oxirida oqimning yozish tomonini yopadi. Server shundan keyin javob beradi.
10. Noma'lum `op` uchun `unsupported` qaytariladi. `args` ichidagi noma'lum maydonlar e'tiborga olinmaydi.

### E.4 Xato kodlari

| Kod | Ma'nosi |
| --- | --- |
| `unauthorized` | `hello` yo'q yoki ruxsatnoma tekshiruvdan o'tmadi; `msg`da D.4 dagi kod turadi |
| `forbidden` | rol yetarli emas yoki amal xavfsizlik qoidasi bilan taqiqlangan |
| `lan_only` | buyruq faqat LAN ulanishida ruxsat etilgan |
| `not_owner` | chaqiruvchi dars egasi emas |
| `busy` | xona band; `err` ichida qo'shimcha `owner_name` va `until_ms` maydonlari bo'ladi |
| `bad_request` | `args` noto'g'ri; sababi `msg`da (masalan `serial_jump`) |
| `not_found` | so'ralgan narsa yo'q |
| `conflict` | serial yoki versiya eski; serial uchun `err` ichida qo'shimcha `stored_serial` maydoni bo'ladi (D.8) |
| `not_paired` | agent holati bu buyruqqa mos emas |
| `too_large` | hajm chegaradan oshdi |
| `unsupported` | noma'lum buyruq |
| `internal` | kutilmagan ichki xato |

### E.5 Buyruqlar katalogi

"Dars egasi" ustunida "ha" bo'lsa, chaqiruvchi shu agentda faol darsning egasi bo'lishi shart, aks holda `not_owner`. "Net" ustuni buyruq internet ulanishida (`via` = `Net`) ruxsat etilishini bildiradi; "yo'q" bo'lsa `lan_only` qaytariladi.

**`linor/session/1`**

| `op` | Rol | Dars egasi | Net | Turi | Phase |
| --- | --- | --- | --- | --- | --- |
| `hello` | istalgan | yo'q | ha | oddiy | 1 |
| `status.get` | teacher | yo'q | ha | oddiy | 1 |
| `lesson.claim` | teacher | yo'q | ha | oddiy | 1 |
| `lesson.renew` | teacher | ha | ha | oddiy | 1 |
| `lesson.release` | teacher | ha | ha | oddiy | 1 |
| `lock.set` | teacher | ha | ha | oddiy | 1 |
| `msg.show` | teacher | ha | ha | oddiy | 1 |
| `power` | teacher | ha | ha | oddiy | 1 |
| `events.sub` | teacher | yo'q | ha | oqim | 2 |
| `guard.lesson.apply` | teacher | ha | faqat `template_id` bilan | oddiy | 2 |
| `guard.lesson.clear` | teacher | ha | ha | oddiy | 2 |
| `guard.now` | teacher | yo'q | ha | oddiy | 2 |
| `template.put` | teacher | yo'q | yo'q | oddiy | 2 |
| `template.list` | teacher | yo'q | ha | oddiy | 2 |
| `template.delete` | teacher | yo'q | yo'q | oddiy | 2 |
| `log.pull` | teacher | yo'q | ha | oddiy | 2 |
| `revocations.get`, `revocations.put` | istalgan | yo'q | yo'q | oddiy | 2 |
| `screen.thumb` | teacher | ha | ha | oqim | 4 |
| `screen.view` | teacher | ha | ha | oqim | 4 |
| `demo.start`, `demo.stop` | teacher | ha | ha | oddiy | 4 |
| `demo.frames` | teacher | ha | ha | yuklash | 4 |
| `relay.start`, `relay.stop` | teacher | ha | ha | oddiy | 6 |
| `audio.start`, `audio.stop` | teacher | ha | ha | oddiy | 6 |
| `audio.frames` | teacher | ha | ha | yuklash | 6 |
| `student.assign`, `student.logout` | teacher | ha | ha | oddiy | 7 |
| `files.push` | teacher | ha | yo'q | yuklash | 7 |
| `files.collect` | teacher | ha | yo'q | oqim | 7 |
| `site.open`, `app.run`, `app.close`, `sound.mute` | teacher | ha | ha | oddiy | 7 |
| `poll.start`, `poll.stop` | teacher | ha | ha | oddiy | 7 |
| `input.start`, `input.stop` | teacher | ha | ha | oddiy | 7 |
| `input.events` | teacher | ha | ha | yuklash | 7 |

**`linor/admin/1`** (faqat `ep_lan`, rol `admin`)

| `op` | Turi | Phase |
| --- | --- | --- |
| `hello` | oddiy | 1 |
| `membership.put`, `agent.rename` | oddiy | 1 |
| `policy.put`, `policy.get` | oddiy | 2 |
| `update.put` | yuklash | 3 |
| `freeze.get`, `freeze.set` | oddiy | 3 |
| `lists.put` | yuklash | 5 |
| `room.put` | oddiy | 6 |
| `roster.put` | oddiy | 7 |
| `agent.unpair` | oddiy | 8 |

**`linor/peer/1`** (faqat `ep_lan`, bir xonadagi agentlar orasida, Phase 6). Buyruqlar: `hello` (args `grant`), `demo.start`, `demo.frames`, `demo.stop`, `audio.start`, `audio.frames`, `audio.stop`. Argumentlari `linor/session/1`dagi shu nomli buyruqlarniki bilan bir xil. Qabul qilish qoidalari Stage 6.6 da.

**Argument va natijalar.** Har buyruq uchun `args` va `data` maydonlari:

- `hello`: args `permit` (SignedDoc), `app_ver`, `lang`. data `agent_pk`, `pc_name`, `agent_ver`, `state`, `room_id`, `time_ms`, `lesson` (LessonState yoki `null`), `caps` (satrlar ro'yxati).
- `LessonState`: `{ lesson_id, owner_pk, owner_name, until_ms }`.
- `caps` qiymatlari Phase bo'yicha qo'shiladi: `lock` (1), `guard` (2), `freeze` (3), `screen` (4), `ext` (5), `net` (6), `tools` (7).
- `status.get`: args bo'sh. data `pc_name`, `agent_ver`, `uptime_ms`, `user` (faol sessiyadagi Windows foydalanuvchi nomi yoki `null`), `locked`, `lesson`, `guard: { base_serial, lesson_active }`, `freeze: { current, next, thaw_boots_left }`, `student: { id, name }` yoki `null`, `active: { exe, title }` yoki `null`, `revocations_serial` (agentda saqlangan bekor qilish hujjatining seriali, D.8). Hali amalga oshirilmagan qismlar uchun standart qiymat: `base_serial` 0, `freeze.current` va `freeze.next` `"unavailable"`, `student` va `active` `null`, `revocations_serial` 0.
- `lesson.claim`: args `lesson_id`, `owner_name`, `force`. data LessonState. Qoidalari 1.4.5 da.
- `lesson.renew`: args `lesson_id`. data `until_ms`.
- `lesson.release`: args `lesson_id`. data bo'sh.
- `lock.set`: args `on`, `text` (0–200 belgi). data bo'sh.
- `msg.show`: args `text` (1–500 belgi), `duration_s` (0–600; 0 bo'lsa o'quvchi yopguncha turadi). data bo'sh.
- `power`: args `action` (`shutdown`, `restart`, `logoff`), `delay_s` (0–600). data bo'sh.
- `events.sub`: args bo'sh. Hodisalar: `status` (data `status.get` natijasi; har o'zgarishda va kamida har 5 soniyada), `blocked` `{ ts_ms, host, rule }`, `hand` `{ on }`, `access_request` `{ host }`, `overlay` `{ used_mb, max_mb, level }` (`level`: `warning`, `critical` yoki `disk_low`; 3.6), `poll_answer` `{ poll_id, option }`.
- `guard.lesson.apply`: args yo `layer` (F.2; faqat `via` = `Lan`), yo `template_id`. data `until_ms`, `effective` (maydonlari 2.5 da).
- `guard.lesson.clear`: args bo'sh.
- `guard.now`: data `active: { exe, title, since_ms }` yoki `null`, `hosts`: oxirgi 20 ta `{ ts_ms, host, action }`.
- `template.put`: args `doc` (SignedDoc `template`). Shartlar: hujjat o'qituvchi imzosiga ega va `signer` `peer_pk`ga teng. Bitta egaga ko'pi bilan 50 ta shablon.
- `template.list`: data `templates`: `{ template_id, name }` ro'yxati, faqat chaqiruvchiniki.
- `template.delete`: args `template_id`.
- `log.pull`: args `after_id`, `limit` (1–5000; `Net`da 500 dan katta qiymat 500 ga kesiladi). data `events` (F.5 dagi qatorlar), `last_id`.
- `screen.thumb`: args `interval_ms` (500–5000), `max_w` (160–640), `quality` (30–80). Hodisalar: `frame` `{ w, h, ts_ms }` va undan keyin bitta ikkilik freym (JPEG); `same` (kadr o'zgarmagan); `nouser` (sessiyada foydalanuvchi yo'q).
- `screen.view`: args `max_w` (640–1920), `fps` (1–10), `quality` (30–85). Javobdan keyin E.6 oqimi. Bitta agentda bir vaqtda bitta `screen.view`.
- `demo.start`: args `demo_id`, `mode` (`full` yoki `window`), `w`, `h`. `demo.frames`: args `demo_id`, keyin mijoz E.6 freymlarini yuboradi. `demo.stop`: args `demo_id`.
- `relay.start`: args `demo_id`, `targets` (`agent_pk` ro'yxati), `grant` (SignedDoc). `relay.stop`: args `demo_id`.
- `audio.start`: args `audio_id`, `sample_rate` (48000), `channels` (1). `audio.frames`: args `audio_id`, keyin har ikkilik freym bitta Opus paketi. `audio.stop`: args `audio_id`.
- `student.assign`: args `student_id`. `student.logout`: args bo'sh.
- `files.push`: args `name`, `size`, `sha256`, `folder`; keyin fayl baytlari 1 MiB li ikkilik freymlarda. `files.collect`: args `folder`; hodisalar `file` `{ rel_path, size }` va uning baytlari, oxirida `done`.
- `site.open`: args `url` (faqat `http://` yoki `https://` bilan boshlanadi). `app.run`: args `launcher_id`. `app.close`: args `exe`. `sound.mute`: args `on`.
- `poll.start`: args `poll_id`, `question`, `options` (2–6 ta satr), `duration_s`. `poll.stop`: args `poll_id`.
- `input.start`: args `mode` (`shared` yoki `exclusive`). `input.events`: har JSON freym bitta kiritish hodisasi (7.8). `input.stop`: args bo'sh.
- `membership.put`: args `doc`. `agent.rename`: args `pc_name` (1–32 belgi, faqat lotin harflari, raqam va chiziqcha).
- `policy.put`: args `doc`; data `serial`. `policy.get`: data `doc` yoki `null`.
- `revocations.put`: args `doc` (SignedDoc `revocations`, D.8); data `serial`. `revocations.get`: args `have` (u64, ixtiyoriy, standart 0); data `serial` (agentda saqlangan hujjatning seriali; hujjat yo’q bo’lsa 0) va `doc` (`serial` `have`dan katta bo’lsa saqlangan SignedDoc, aks holda `null`). Ikkalasi `linor/session/1`da.
- `update.put`: args `manifest` (SignedDoc), `size`, `sha256`; keyin paket baytlari.
- `freeze.get`: data `current`, `next`, `thaw_boots_left`, `overlay: { type, max_mb, used_mb }`, `disk_free_mb` (3.6). `freeze.set`: args `mode` (`frozen` yoki `thawed`), `thaw_boots` (0–10), `reboot`.
- `lists.put`: args `name`, `size`, `sha256`, `count`; keyin fayl baytlari.
- `room.put`: args `doc` (SignedDoc `room`); `org_pk` joriysiga teng bo'lishi shart. `roster.put`: args `doc`. `agent.unpair`: args bo'sh.

### E.6 Plitka oqimi

1. Kadr `TILE_SIZE` x `TILE_SIZE` plitkalarga bo'linadi. Chekkadagi plitkalar kichikroq bo'lishi mumkin. `tx` ustun raqami, `ty` qator raqami, ikkalasi 0 dan boshlanadi.
2. Har kadr oldidan JSON freym: `{"ev":"tiles","seq":<u64>,"w":<px>,"h":<px>,"full":<bool>,"n":<plitkalar soni>,"ts_ms":<ms>,"cx":<int>,"cy":<int>}`. `cx` va `cy` kursor koordinatasi, noma'lum bo'lsa -1.
3. Undan keyin `n` ta ikkilik freym keladi. Har birida: 2 bayt `tx` (u16, big-endian), 2 bayt `ty` (u16, big-endian), keyin JPEG baytlari.
4. Yuboruvchi har plitkaning xom BGRA baytlaridan `xxh3_64` xesh hisoblaydi va faqat oxirgi yuborilganidan farq qilgan plitkalarni yuboradi. `n` 0 bo'lgan kadr yuborilmaydi.
5. To'liq kadr (`full` = `true`, barcha plitkalar) to'rt holda yuboriladi: oqim boshida, o'lcham o'zgarganda, har `FULL_FRAME_EVERY_MS`da va qabul qiluvchi so'raganda.
6. Qabul qiluvchi birinchi to'liq kadr kelmaguncha hech narsa chizmaydi. `seq` ketma-ketligi uzilsa, keyingi to'liq kadrgacha chizishni to'xtatadi.
7. `screen.view` oqimida to'liq kadr so'rash: mijoz shu oqimga `{"cmd":"refresh"}` JSON freymini yuboradi.

### E.7 Mahalliy pipe protokoli

Uchala pipe'da E.3 dagi freyming ishlatiladi. Xabar shakli `{"t":"<tur>", ...}`. Javob kutiladigan xabarda `rid` (UUID) bo'ladi, javob `{"t":"re","rid":"...","ok":true}` yoki `{"t":"re","rid":"...","ok":false,"msg":"..."}`.

**Helper pipe**

| Yo'nalish | `t` | Maydonlar | Phase |
| --- | --- | --- | --- |
| helper → agent | `ready` | `session_id`, `user` | 1 |
| agent → helper | `lock` | `on`, `title`, `text` | 1 |
| helper → agent | `active_window` | `exe`, `title`, `pid`, `ts_ms` | 2 |
| helper → agent | `idle` | `idle` (bool), `ts_ms` | 2 |
| agent → helper | `cap.thumb` | `rid`, `max_w`, `quality`; javob `re` (`w`, `h`) va bitta ikkilik freym | 4 |
| agent → helper | `cap.view.start` | `max_w`, `fps`, `quality`; helper E.6 freymlarini yubora boshlaydi | 4 |
| agent → helper | `cap.view.refresh`, `cap.view.stop` | maydonsiz | 4 |
| agent → helper | `sound.mute` | `on` | 7 |
| agent → helper | `app.close` | `exe` | 7 |
| agent → helper | `input.mode` | `mode` (`none`, `shared`, `exclusive`) | 7 |
| agent → helper | `input.ev` | 7.8 dagi hodisa | 7 |
| agent → helper | `clipboard.guard` | `on` | 7 |

**UI pipe**

| Yo'nalish | `t` | Maydonlar | Phase |
| --- | --- | --- | --- |
| ui → agent | `ready` | `session_id` | 1 |
| agent → ui | `config` | `lang`, `pc_name`, `pc_code`, `pc_code_long`, `state` | 1 |
| agent → ui | `tray` | `state` (`normal`, `lesson`, `viewing`) | 1 |
| agent → ui | `msg` | `text`, `duration_s` | 1 |
| agent → ui | `notice` | `code`, `params` | 3 |
| agent → ui | `demo.start` | `mode`, `w`, `h`; keyin E.6 freymlari; oxirida `demo.stop` | 4 |
| agent → ui | `audio.start`, `audio.stop` | `sample_rate`, `channels`; orasida ikkilik freymlar | 6 |
| ui → agent | `hand` | `on` | 7 |
| agent → ui | `login.show`, `login.assign`, `login.state` | 7.3 da | 7 |
| ui → agent | `login.try`, `login.confirm` | 7.3 da | 7 |
| agent → ui | `file.save`, `file.chunk`, `file.end`, `file.collect`, `open`, `run`, `poll.show` | 7.4–7.6 da | 7 |
| ui → agent | `file.data`, `poll.answer` | 7.4–7.6 da | 7 |

**NMH pipe** (Phase 5)

| Yo'nalish | `t` | Maydonlar |
| --- | --- | --- |
| nmh → agent | `hello` | `browser` (`chrome` yoki `edge`), `ext_ver` |
| agent → nmh | `rules` | `version`, `mode`, `block`, `allow`, `lang` |
| nmh → agent | `page` | `host`, `path`, `title`, `tab_id`, `ts_ms`, `active` |
| nmh → agent | `request_access` | `host` |
| nmh → agent | `check` | `rid`, `host`, `path`; javob `re` (`action`, `reason`) |

## F. Ma'lumot formatlari: siyosat, loglar, bazalar

Bu bo'limdagi formatlar agent va o'qituvchi ilovasi o'rtasidagi shartnoma: maydon nomi, turi va standart qiymati aynan shunday bo'ladi.

### F.1 Asosiy siyosat (`policy_base`)

Asosiy siyosat bitta xonaga tegishli. Uni admin imzolaydi, agent `state\policy_base.json` faylida `SignedDoc` holida saqlaydi. Nuqtali nom ichma-ich obyektni bildiradi: `guard.block` JSON'da `{"guard":{"block":[...]}}` bo'ladi. Yo'q maydon o'rniga standart qiymat olinadi. "Phase" ustuni maydon qaysi Phase'dan boshlab bajarilishini bildiradi; undan oldin maydon saqlanadi, lekin ta'sir qilmaydi.

| Maydon | Turi | Standart | Phase | Ma'nosi |
| --- | --- | --- | --- | --- |
| `serial` | u64 | majburiy | 2 | har nashrda 1 ga oshadi |
| `room_id` | UUID | majburiy | 2 | agentning xonasiga teng bo'lishi shart |
| `issued_ms` | i64 | majburiy | 2 | imzolangan vaqt |
| `lang` | satr | `uz-Latn` | 2 | o'quvchi UI tili (B.8) |
| `guard.mode` | `blocklist` / `allowlist` | `blocklist` | 2 | `allowlist`da faqat `guard.allow`dagi saytlar ochiq |
| `guard.block` | qoidalar | `[]` | 2 | yumshoq blok: o'qituvchi dars davomida ocha oladi |
| `guard.hard` | qoidalar | `[]` | 2 | qat'iy blok: dars qatlami ocha olmaydi |
| `guard.allow` | qoidalar | `[]` | 2 | istisnolar; `allowlist` rejimida ruxsat etilgan saytlar |
| `guard.safe_search` | bool | `true` | 2 | qidiruv tizimlarida xavfsiz qidiruv |
| `guard.youtube` | `off` / `moderate` / `strict` | `off` | 2 | YouTube cheklangan rejimi |
| `guard.upstream` | IP satrlar | `[]` | 2 | bo'sh bo'lsa DNS serverlar avtomatik aniqlanadi (2.4) |
| `guard.fail_mode` | `closed` / `open` | `closed` | 2 | agent ishlamay qolganda internet yopiq qoladi yoki ochiladi (2.4) |
| `guard.categories` | obyekt: nom → `off` / `block` / `hard` | `{}` | 5 | kategoriya ro'yxatlari |
| `lesson.may_allow` | `soft` / `none` | `soft` | 2 | o'qituvchi yumshoq blokni dars davomida ocha oladimi |
| `lesson.may_allowlist` | bool | `true` | 2 | o'qituvchi "faqat shu saytlar" rejimini yoqa oladimi |
| `lesson.may_open_categories` | satrlar | `[]` | 5 | o'qituvchi ocha oladigan kategoriyalar |
| `lesson.may_dev_mode` | bool | `true` | 5 | o'qituvchi dasturlash rejimini yoqa oladimi |
| `logs.sites` | bool | `true` | 2 | sayt nomlari logga yoziladi |
| `logs.apps` | bool | `true` | 2 | faol dastur nomi logga yoziladi |
| `logs.titles` | bool | `true` | 2 | oyna sarlavhasi logga yoziladi |
| `logs.retention_days` | 1–365 | 30 | 2 | loglar saqlanadigan muddat |
| `freeze.overlay_type` | `disk` / `ram` | `disk` | 3 | UWF overlay turi |
| `freeze.overlay_mb` | butun son | 0 | 3 | overlay hajmi; 0 bo'lsa avtomatik (3.5) |
| `freeze.warn_pct`, `freeze.crit_pct` | 1–99 | 70, 90 | 3 | overlay to'lishining ogohlantirish chegaralari |
| `freeze.maintenance` | obyekt | `{"enabled":false,"weekday":6,"hour":22}` | 3 | xizmat oynasi; `weekday` 1 (dushanba) – 7 (yakshanba), `hour` mahalliy vaqt |
| `browser.force_extension` | bool | `true` | 5 | Linor Guard kengaytmasi majburiy o'rnatiladi |
| `browser.incognito` | bool | `false` | 5 | `true` bo'lsa inkognito rejimi ruxsat etiladi |
| `browser.devtools` | bool | `false` | 5 | `true` bo'lsa dasturchi vositalari ruxsat etiladi |
| `apps.applocker` | `off` / `audit` / `enforce` | `off` | 5 | AppLocker rejimi |
| `apps.allow_paths` | satrlar | `[]` | 5 | qo'shimcha ruxsat etilgan papkalar |
| `apps.deny_exe` | satrlar | `[]` | 5 | taqiqlangan dasturlarning fayl nomlari |
| `apps.launchers` | obyektlar: `id`, `name`, `path`, `args` | `[]` | 7 | o'qituvchi masofadan ishga tushira oladigan dasturlar |
| `login.mode` | `off` / `seat` / `pin` | `off` | 7 | o'quvchining kirish usuli |
| `login.auto_logout_min` | 0–240 | 0 | 7 | harakatsizlikdan keyin chiqish; 0 bo'lsa o'chiq |

**Tekshiruv qoidalari.** Bittasi buzilsa, butun hujjat `bad_request` bilan rad etiladi.

1. `guard.block`, `guard.hard`, `guard.allow` har biri ko'pi bilan 5000 ta qoida. Har qoida F.3 bo'yicha kanonik shaklda.
2. Yo'l qoidasi faqat `guard.block` va `guard.hard` ichida bo'lishi mumkin.
3. Kategoriya nomi `^[a-z0-9_]{1,32}$` ga mos.
4. `apps.deny_exe` elementi `^[a-z0-9._-]{1,64}\.exe$` ga mos.
5. `apps.allow_paths` elementi to'liq Windows yo'li, `\` bilan tugaydi, `*` va `?` belgilarisiz, uzunligi 260 dan oshmaydi.
6. `guard.upstream` elementi to'g'ri IPv4 yoki IPv6 manzil, ko'pi bilan 4 ta.
7. `freeze.warn_pct` `freeze.crit_pct`dan kichik.
8. `apps.launchers` ko'pi bilan 50 ta; `id` UUID, `name` 1–40 belgi, `path` `.exe` bilan tugaydigan to'liq yo'l.

### F.2 Dars qatlami (`layer`)

| Maydon | Turi | Standart | Phase | Ma'nosi |
| --- | --- | --- | --- | --- |
| `mode` | `inherit` / `allowlist` | `inherit` | 2 | `allowlist`da faqat `allow`dagi saytlar ochiq |
| `allow` | domen qoidalari | `[]` | 2 | dars davomida ochiladigan saytlar |
| `block` | qoidalar | `[]` | 2 | dars davomida yopiladigan saytlar |
| `duration_ms` | 60000 – `LESSON_LAYER_MAX_MS` | `LESSON_LAYER_MAX_MS` | 2 | qatlamning eng uzoq muddati |
| `open_categories` | satrlar | `[]` | 5 | dars davomida ochiladigan kategoriyalar |
| `block_exe` | satrlar | `[]` | 5 | dars davomida yopiladigan dasturlar |
| `dev_mode` | bool | `false` | 5 | dasturlash rejimi (5.6) |
| `sticky` | bool | `false` | 7 | `true` bo'lsa qatlam dars uzilsa ham muddatigacha qoladi |

`allow` va `block` har biri ko'pi bilan 500 ta qoida. Agent qatlamni `state\policy_lesson.json` faylida shu shaklda saqlaydi:

```json
{
  "layer": { "mode": "inherit", "allow": [], "block": ["youtube.com"] },
  "owner_pk": "<hex>",
  "owner_name": "Sadikov K.",
  "lesson_id": "<uuid>",
  "template_id": null,
  "applied_ms": 1766400000000,
  "until_ms": 1766428800000
}
```

**Qatlamning umri.**

1. `guard.lesson.apply` qatlamni o'rnatadi va oldingisini to'liq almashtiradi. `until_ms` = hozirgi vaqt + `duration_ms`.
2. Qatlam uch holda o'chadi: `guard.lesson.clear` kelganda; `until_ms` yetganda; dars tugaganda (bo'shatish, muddati o'tishi yoki boshqa o'qituvchi egallashi) va `sticky` `false` bo'lsa.
3. `sticky` `true` bo'lsa, qatlam dars tugasa ham `until_ms`gacha qoladi. Yangi dars egasi uni tozalashi yoki almashtirishi mumkin.
4. Agent ishga tushganda fayl o'qiladi. `until_ms` o'tgan bo'lsa yoki `sticky` `false` bo'lsa, fayl o'chiriladi.
5. Qatlam o'rnatilganda, o'chganda va asosiy siyosat almashganda agent `ipconfig /flushdns` buyrug'ini bajaradi.

### F.3 Qoida sintaksisi

Qoida ikki xil bo'ladi: domen qoidasi (`example.com`) va yo'l qoidasi (`youtube.com/shorts`). Ichida `/` bo'lgan qoida yo'l qoidasi.

**Kanonik shakl.**

1. Domen: kichik harfli ASCII (xalqaro nomlar `idna` bilan punycode'ga o'tkaziladi), label'lar `.` bilan ajratilgan, faqat `a-z`, `0-9`, `-` belgilari, uzunligi 1–253, boshida va oxirida nuqta yo'q.
2. Yo'l qoidasi: `<domen>/<yo'l>`. `<yo'l>` 1–200 belgi, boshida va oxirida `/` yo'q, ichida `?`, `#` va bo'sh joy yo'q.

**Normallashtirish (`normalize_rule`).** Foydalanuvchi kiritgan matn shu tartibda kanonik shaklga keltiriladi:

1. Ikki chetidagi bo'sh joylar olib tashlanadi, matn kichik harfga o'tkaziladi.
2. Boshidagi `||` va oxiridagi `^` olib tashlanadi.
3. Boshidagi `http://` yoki `https://` olib tashlanadi.
4. `?` yoki `#` dan boshlab oxirigacha bo'lgan qism olib tashlanadi.
5. Matn birinchi `/` bo'yicha domen va yo'lga ajratiladi. Yo'lning oxiridagi `/` belgilari olib tashlanadi; yo'l bo'sh qolsa, qoida domen qoidasi bo'ladi.
6. Domen ichida `@` bo'lsa, xato. Oxiridagi `:<raqamlar>` (port) olib tashlanadi. Boshidagi `www.` olib tashlanadi.
7. Domen `idna` bilan ASCII'ga o'tkaziladi va 1-band bo'yicha tekshiriladi. Mos kelmasa, xato.

**Moslik.**

1. Domen qoidasi `r` host `h`ga mos keladi, agar `h` `r`ga teng bo'lsa yoki `h` `"." + r` bilan tugasa.
2. Qoidaning aniqligi uning label'lari soni: `google.com` uchun 2, `docs.google.com` uchun 3.
3. Yo'l qoidasi `d/q` URL'ga mos keladi, agar `d` hostga 1-band bo'yicha mos kelsa va URL yo'li `"/" + q`ga teng bo'lsa yoki `"/" + q + "/"` bilan boshlansa.
4. Yo'l qoidalarini faqat brauzer kengaytmasi bajaradi (Phase 5). DNS qarorida ular hisobga olinmaydi.

### F.4 Qaror algoritmi

Belgilar: `B` — asosiy siyosat, `L` — kuchdagi dars qatlami (bo'lmasa "yo'q"), `h` — so'ralgan host. `SYSTEM_ALLOW` = `msftconnecttest.com`, `msftncsi.com`.

**`layer_decision(allow, block, h)`**

1. `a` = `allow` ichida `h`ga mos domen qoidalarining eng katta aniqligi; mos qoida bo'lmasa 0.
2. `b` = `block` uchun xuddi shunday.
3. `a` va `b` ikkalasi 0 bo'lsa, natija `None`.
4. `b >= a` bo'lsa, natija `Block`; aks holda `Allow`.

**`decide(h)`**

1. `h` `B.guard.hard`dagi domen qoidasiga yoki darajasi `hard` bo'lgan kategoriyaga mos kelsa: `Block`, sabab `hard` yoki `hard_cat:<nom>`.
2. `h` `SYSTEM_ALLOW`dagi domenga yoki xona hujjatidagi rele hostiga mos kelsa: `Allow`.
3. `cats` = darajasi `block` bo'lgan kategoriyalar. `L` bor bo'lsa, `cats`dan `L.open_categories` va `B.lesson.may_open_categories` kesishmasi chiqarib tashlanadi.
4. `base` = `layer_decision(B.guard.allow, B.guard.block, h)`.
5. `base` `None` bo'lib, `h` `cats`dagi kategoriyaga mos kelsa: `base` = `Block`, sabab `base_cat:<nom>`.
6. `base` hali ham `None` bo'lib, `B.guard.mode` `allowlist` bo'lsa: `base` = `Block`, sabab `base_allowlist`.
7. `L` bor bo'lsa, `les` = `layer_decision(L.allow, L.block, h)` hisoblanadi va quyidagilar tartib bilan tekshiriladi:
   - `les` `Block` bo'lsa: `Block`, sabab `lesson`.
   - `L.mode` `allowlist`, `B.lesson.may_allowlist` `true` va `les` `Allow` bo'lmasa: `Block`, sabab `lesson_allowlist`.
   - `les` `Allow` bo'lsa: `base` `Block` va `B.lesson.may_allow` `none` bo'lsa `Block` (sabab `base`niki), aks holda `Allow`.
8. `base` `Block` bo'lsa: `Block`, sabab `base` (4-qadamdan), `base_cat:<nom>` yoki `base_allowlist`.
9. Aks holda `Allow`.

**DNS javob tartibi.** So'rov nomi `h`, turi `t`.

1. So'rovda aynan bitta savol bo'lmasa, sinf `IN` bo'lmasa yoki opcode `QUERY` bo'lmasa: so'rov o'zgarishsiz upstream'ga uzatiladi.
2. `h` kichik harfga o'tkaziladi, oxiridagi nuqta olib tashlanadi.
3. `h` `use-application-dns.net`ga teng bo'lsa: `NXDOMAIN`.
4. `h` bitta label'dan iborat bo'lsa, `localhost` bo'lsa yoki `.local`, `.lan`, `.home.arpa`, `.in-addr.arpa`, `.ip6.arpa` bilan tugasa: siyosatsiz upstream'ga uzatiladi, logga yozilmaydi.
5. `decide(h)` `Block` bo'lsa: `A` uchun `0.0.0.0`, `AAAA` uchun `::`, boshqa turlar uchun javobsiz `NOERROR`. TTL 10. Log `dns_block`.
6. `h` quyidagi jadvalda bo'lsa va sozlamasi yoqilgan bo'lsa: `A` va `AAAA` uchun maqsad host upstream'dan so'raladi va uning manzillari `h` nomi ostida qaytariladi (CNAME yozuvi qo'shilmaydi). `HTTPS` (65) va `SVCB` (64) turlari uchun javobsiz `NOERROR`. Boshqa turlar upstream'ga uzatiladi.
7. Qolgan hollarda so'rov upstream'ga uzatiladi. Log `dns_ok`.
8. Upstream'dan kelgan har javobda 60 dan katta TTL 60 ga tushiriladi.

| Sozlama | Hostlar (aniq tenglik) | Maqsad host |
| --- | --- | --- |
| `guard.safe_search` | `lists/builtin/google_domains.txt`dagi har `d` domen uchun `d` va `www.d` | `forcesafesearch.google.com` |
| `guard.safe_search` | `bing.com`, `www.bing.com` | `strict.bing.com` |
| `guard.safe_search` | `duckduckgo.com`, `www.duckduckgo.com` | `safe.duckduckgo.com` |
| `guard.safe_search` | `yandex.ru`, `yandex.com`, `yandex.uz`, `ya.ru` va ularning `www.` shakllari | `familysearch.yandex.ru` |
| `guard.youtube` = `strict` | `www.youtube.com`, `m.youtube.com`, `youtubei.googleapis.com`, `youtube.googleapis.com`, `www.youtube-nocookie.com` | `restrict.youtube.com` |
| `guard.youtube` = `moderate` | yuqoridagi besh host | `restrictmoderate.youtube.com` |

### F.5 Agent bazasi (`db\linor.sqlite`)

```sql
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE events (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  ts_ms INTEGER NOT NULL,
  kind TEXT NOT NULL,
  host TEXT,
  detail TEXT,
  student_id TEXT
);
CREATE INDEX events_ts ON events (ts_ms);
```

1. Ochilganda: `PRAGMA journal_mode=WAL`, `PRAGMA synchronous=NORMAL`, `PRAGMA busy_timeout=5000`.
2. `meta` kalitlari: `schema_version` (`1`), `pc_name`, `last_boot_ms`.
3. `detail` JSON satr yoki `NULL`. `student_id` Phase 7 dan boshlab to'ldiriladi.
4. Bazaga faqat agent yozadi. Yozuvlar bitta navbat orqali, 1 soniyada bir marta to'plab yoziladi.
5. Tozalash kuniga bir marta: `logs.retention_days`dan eski qatorlar o'chiriladi. Qatorlar soni 500000 dan oshsa, eng eskilari o'chiriladi.

| `kind` | `host` | `detail` | Phase |
| --- | --- | --- | --- |
| `boot` | — | `{"ver"}` | 1 |
| `lesson_start` | — | `{"lesson_id","owner_pk","owner_name"}` | 1 |
| `lesson_end` | — | `{"lesson_id","reason"}`; `reason`: `release`, `expired`, `takeover` | 1 |
| `lock`, `unlock` | — | `{"by"}` | 1 |
| `power` | — | `{"action","by"}` | 1 |
| `policy` | — | `{"serial"}` | 2 |
| `layer_on`, `layer_off` | — | `{"template_id","by"}` | 2 |
| `dns_block` | host | `{"rule"}`: F.4 dagi sabab | 2 |
| `dns_ok` | host | `NULL` | 2 |
| `app` | — | `{"exe","title"}` | 2 |
| `update` | — | `{"from","to","result"}` | 3 |
| `freeze` | — | `{"mode","thaw_boots","by"}` | 3 |
| `overlay` | — | `{"level","used_mb"}` | 3 |
| `page` | host | `{"path","title"}` | 5 |
| `app_block` | — | `{"exe","source"}`; `source`: `applocker`, `guard` | 5 |
| `login`, `logout` | — | `{"student_id","name","mode"}` | 7 |
| `file` | — | `{"dir","name","size"}`; `dir`: `push`, `collect` | 7 |

**Takrorni kesish.**

1. `dns_ok`: bitta host uchun 5 daqiqada ko'pi bilan bitta qator. `logs.sites` `false` bo'lsa yozilmaydi.
2. `dns_block`: bitta host uchun 10 soniyada ko'pi bilan bitta qator.
3. `app`: faol oyna o'zgarganda yoziladi, lekin 5 soniyada ko'pi bilan bitta qator (oxirgisi). `logs.apps` `false` bo'lsa yozilmaydi; `logs.titles` `false` bo'lsa `title` bo'sh satr bo'ladi. `title` 120 belgigacha qisqartiriladi.
4. `page`: `path` 200 belgigacha qisqartiriladi, so'rov qismi (`?` dan keyingisi) hech qachon yozilmaydi.

### F.6 Tarjima fayllari

1. Fayllar: `locales/<til>.json`. Har fayl tekis obyekt: kalit → matn.
2. Kalit shakli: `bo'lim.nom`, faqat kichik lotin harflari, raqam, `_` va `.`. Masalan `lock.title`, `teacher.room.busy`.
3. O'zgaruvchi `{{nom}}` ko'rinishida yoziladi.
4. Frontend: `i18next` va `react-i18next`, sozlamasi `packages/ui-kit` ichida. Topilmagan kalit uchun `uz-Latn` matni olinadi.
5. Rust: `linor_core::i18n::t(lang, key, params)`. Fayllar `include_str!` bilan dasturga kiritiladi. Qulflash ekrani va boshqa WebView'siz matnlar shu funksiyadan oladi.
6. Kodda foydalanuvchi ko'radigan matn to'g'ridan-to'g'ri yozilmaydi, faqat kalit orqali olinadi.
7. RPC xatosidagi `msg` foydalanuvchiga ko'rsatilmaydi. UI `err.code` bo'yicha `error.<kod>` kalitidagi matnni ko'rsatadi.
8. Test: to'rtta faylning kalitlari to'plami bir xil va hech bir qiymat bo'sh emas; `uz-Latn.json` qiymatlarida U+2019, U+2018, U+02BB, U+02BC va U+0060 belgilari yo’q. O’zbek lotin matnida `o` va `g` harflaridan keyingi belgi ham, tutuq belgisi ham faqat ASCII apostrofi (U+0027) bilan yoziladi; shu rejadan ko’chirilgan matnda boshqa shakl uchrasa, ASCII apostrofiga almashtiriladi.

### F.7 O'quvchilar ro'yxati (`roster`)

```json
{
  "serial": 4,
  "issued_ms": 1766400000000,
  "students": [
    { "id": "<uuid>", "name": "Aliyev Vali", "class": "5-A",
      "pin": { "salt": "<hex>", "hash": "<hex>" } }
  ],
  "seats": { "5-A": { "<agent_pk>": "<student id>" } }
}
```

1. Ro'yxat butun tashkilot uchun bitta. Uni admin imzolaydi va har agentga `roster.put` bilan yuboradi.
2. `pin` `null` bo'lishi mumkin. PIN 4–6 ta raqam, B.6 dagi PIN parametrlari bilan xeshlanadi.
3. Agent ro'yxatni faqat admin imzosi to'g'ri va `serial` saqlanganidan katta bo'lsa qabul qiladi.
4. Chegara: 2000 ta o'quvchi. Oshsa, `too_large`.

### F.8 Yangilanish paketi (`.lnrpkg`)

Paket zip arxiv. Ichida `manifest.json` (`SignedDoc`, turi `update_manifest`) va `files/<nom>` yozuvlari bor. Manifest payload'i:

```json
{
  "product": "linor-student",
  "version": "0.3.1",
  "created_ms": 1766400000000,
  "min_launcher": "0.1.0",
  "files": [ { "name": "linor-agent.exe", "size": 1234567, "sha256": "<hex>" } ]
}
```

Agent paketni quyidagi shartlarning hammasi bajarilsagina qabul qiladi. Birinchi bajarilmagan shart `bad_request` qaytaradi, `msg`da shart raqami turadi.

1. Qabul qilingan baytlarning SHA-256 xeshi va hajmi `update.put` argumentlaridagi `sha256` va `size`ga teng.
2. Arxivda faqat `manifest.json` va `files/<nom>` yozuvlari bor; `<nom>` `^[a-z0-9-]+\.exe$` ga mos.
3. Manifest imzosi `RELEASE_PK` bilan to'g'ri, `kind` `update_manifest`.
4. `product` `linor-student`ga teng.
5. `version` joriy versiyadan katta (`semver` bo'yicha).
6. `min_launcher` registry'dagi `LauncherVersion`dan katta emas.
7. `files`dagi har fayl arxivda bor, hajmi va xeshi mos; arxivda ro'yxatdan tashqari fayl yo'q.
8. `files` ichida `linor-agent.exe`, `linor-helper.exe`, `linor-student-ui.exe` bor. Phase 5 dan boshlab `linor-nmh.exe` ham bo'lishi shart.
9. Ochilgan fayllarning umumiy hajmi 200 MiB dan oshmaydi.

### F.9 O'qituvchi bazasi (`teacher.sqlite`)

```sql
-- schema_version 1 (Phase 1)
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE rooms (
  room_id TEXT PRIMARY KEY, name TEXT NOT NULL, doc TEXT NOT NULL,
  sort INTEGER NOT NULL DEFAULT 0, created_ms INTEGER NOT NULL
);
CREATE TABLE agents (
  agent_pk TEXT PRIMARY KEY, room_id TEXT NOT NULL, pc_name TEXT NOT NULL,
  state TEXT NOT NULL,              -- pending | active | removed | ignored
  membership_doc TEXT, last_ip TEXT, last_seen_ms INTEGER, agent_ver TEXT,
  seat_x INTEGER, seat_y INTEGER,
  base_serial INTEGER NOT NULL DEFAULT 0, last_log_id INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE permits (
  serial TEXT PRIMARY KEY, holder_pk TEXT NOT NULL, holder_name TEXT NOT NULL,
  roles TEXT NOT NULL, rooms TEXT NOT NULL,
  not_before_ms INTEGER NOT NULL, not_after_ms INTEGER NOT NULL,
  doc TEXT NOT NULL, mine INTEGER NOT NULL DEFAULT 0, revoked INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE lessons (
  lesson_id TEXT PRIMARY KEY, room_id TEXT NOT NULL,
  started_ms INTEGER NOT NULL, ended_ms INTEGER
);
CREATE TABLE audit (
  id INTEGER PRIMARY KEY AUTOINCREMENT, ts_ms INTEGER NOT NULL,
  action TEXT NOT NULL, target TEXT, detail TEXT
);

-- schema_version 2 (Phase 2)
CREATE TABLE policies (
  room_id TEXT PRIMARY KEY, draft TEXT NOT NULL,
  published_serial INTEGER NOT NULL DEFAULT 0, published_doc TEXT,
  updated_ms INTEGER NOT NULL
);
CREATE TABLE templates (
  template_id TEXT PRIMARY KEY, name TEXT NOT NULL, layer TEXT NOT NULL,
  doc TEXT, updated_ms INTEGER NOT NULL
);
CREATE TABLE template_sync (
  template_id TEXT NOT NULL, agent_pk TEXT NOT NULL, updated_ms INTEGER NOT NULL,
  PRIMARY KEY (template_id, agent_pk)
);
CREATE TABLE events (
  id INTEGER PRIMARY KEY AUTOINCREMENT, agent_pk TEXT NOT NULL, src_id INTEGER NOT NULL,
  ts_ms INTEGER NOT NULL, kind TEXT NOT NULL, host TEXT, detail TEXT, student_id TEXT,
  UNIQUE (agent_pk, src_id)
);
CREATE INDEX events_ts ON events (ts_ms);
CREATE INDEX events_host ON events (host);

-- schema_version 3 (Phase 7)
CREATE TABLE students (
  student_id TEXT PRIMARY KEY, name TEXT NOT NULL, class TEXT NOT NULL,
  pin_salt TEXT, pin_hash TEXT, active INTEGER NOT NULL DEFAULT 1
);
CREATE TABLE seats (
  class TEXT NOT NULL, agent_pk TEXT NOT NULL, student_id TEXT NOT NULL,
  PRIMARY KEY (class, agent_pk)
);
CREATE TABLE attendance (
  lesson_id TEXT NOT NULL, student_id TEXT NOT NULL, agent_pk TEXT NOT NULL,
  ts_ms INTEGER NOT NULL, PRIMARY KEY (lesson_id, student_id)
);
```

1. `meta` kalitlari: `schema_version`, `org_pk`, `org_name`, `my_name`, `lang`, `roster_serial`.
2. Migratsiya: `schema_version` joriy koddagidan kichik bo'lsa, yetishmayotgan bloklar tartib bilan bitta tranzaksiyada bajariladi. Mavjud jadval hech qachon o'chirilmaydi.
3. `doc` ustunlarida `SignedDoc`ning JSON matni turadi. `roles` va `rooms` JSON ro'yxat.
4. `audit.action` qiymatlari: `admin_unlock`, `agent_approve`, `agent_remove`, `policy_publish`, `logs_view`, `report_export`, `permit_issue`, `permit_revoke`, `freeze_set`, `update_push`, `lesson_force`.
5. O'qituvchi bazasidagi `events` jadvali agentlardan olingan loglarning nusxasi. `logs.retention_days` muddatidan eski qatorlar ilova ochilganda o'chiriladi.

### F.10 Fayl turlari

| Kengaytma | Mazmuni | Kim yaratadi | Phase |
| --- | --- | --- | --- |
| `.lnrroom` | `SignedDoc` (`room`) JSON matni | Boshqaruv, xonani eksport qilish | 1 |
| `.lnrkey` | tashkilot kaliti zaxirasi (D.7) | Boshqaruv, zaxira | 1 |
| `.lnrrecovery` | tiklash kaliti, `org_key.json` formatida (audit H01-04) | Boshqaruv, zaxira | 8 |
| `.lnrpkg` | yangilanish paketi (F.8) | `cargo xtask package-update` | 3 |
| `.lnrteacher` | `{"v":1,"teacher_pk":"<hex>","name":"..."}` | yangi o'qituvchining ilovasi | 8 |
| `.lnrpermit` | `{"v":1,"permit":<SignedDoc>,"rooms":[<SignedDoc>],"agents":[{"agent_pk","room_id","pc_name"}]}` | Boshqaruv, o'qituvchilar | 8 |

`.lnrpkg`dan boshqa hamma fayl UTF-8 JSON.

## Phase 0 — Tayyorgarlik va texnik sinovlar

Bu Phase mahsulot kodi yozmaydi: repozitoriyni ochadi va eng xavfli sakkizta texnik taxminni kichik sinov dasturlari bilan tekshiradi.

**Raqamlash.** Har Point raqami `Phase.Stage.tartib` ko'rinishida: `1.4.5` — Phase 1, Stage 1.4, 5-point. Commit yozuvida u `P1.S4.5` bo'ladi.

**Sinov dasturlari qoidasi.** Har sinov `spikes/<nom>/` papkasida alohida cargo loyihasi, workspace'ga kirmaydi. Uning kodi mahsulotga ko'chirilmaydi, faqat hisoboti ishlatiladi. Har hisobot `docs/spikes/<nom>.md` fayliga yoziladi va oxirida `kalit: qiymat` qatorlaridan iborat "Natija" bo'limi bo'ladi.

### Stage 0.1 — Repozitoriy va vositalar

**Maqsad:** bo'sh, lekin barcha tekshiruvlardan o'tadigan repozitoriy.

1. C.3 dagi vositalar o'rnatiladi. Har birining versiyasi `docs/DECISIONS.md` fayliga "Toolchain" sarlavhasi ostida yoziladi.
2. `linor` papkasida `git init` bajariladi. Ildiz `Cargo.toml` yaratiladi: `[workspace]`, `resolver = "2"`, `members = ["crates/*", "xtask"]`, `exclude = ["spikes"]`; `[workspace.package]` ichida `version = "0.0.0"`, `edition = "2021"`.
3. `rust-toolchain.toml` yaratiladi: `channel = "stable"`, `targets = ["x86_64-pc-windows-msvc"]`.
4. To'rtta bo'sh kutubxona crate'i yaratiladi: `crates/linor-core`, `crates/linor-net`, `crates/linor-win`, `crates/linor-store`. Har birida `version.workspace = true`, `edition.workspace = true`. `linor-win/src/lib.rs` birinchi qatori `#![cfg(windows)]`.
5. `xtask` crate'i yaratiladi (binar). `clap` bilan buyruqlar ro'yxati e'lon qilinadi; hozircha har buyruq `not implemented yet` deb chiqadi va 1 kod bilan tugaydi. `.cargo/config.toml` ichida `[alias] xtask = "run --package xtask --"` yoziladi.
6. `package.json` (ildiz, `"private": true`) va `pnpm-workspace.yaml` yaratiladi. Paketlar ro'yxati: `apps/student/ui`, `apps/teacher`, `packages/*`, `extension`.
7. `locales/` ichida to'rtta fayl yaratiladi (B.8). Har birida bitta kalit: `"app.name": "Linor"`.
8. `docs/` ichida `DECISIONS.md`, `BLOCKERS.md`, `TESTLOG.md` yaratiladi, har birida faqat sarlavha. Odam shu rejani `docs/PLAN.md` qilib saqlaydi.
9. `scripts/check.ps1` yaratiladi. Ikki rejimi bor; har biri birinchi xatoda to'xtaydi va nol bo'lmagan kod qaytaradi. To’liq rejim (parametrsiz) A.2 ning 3-bandidagi olti buyruqni tartib bilan bajaradi. Tez rejim (`-Fast`) `git status --porcelain` va `git diff --name-only HEAD` bo’yicha o’zgargan fayllarni aniqlaydi va yo’liga qarab paketga biriktiradi: cargo paketlari `crates/<nom>`, `apps/student/<nom>`, `apps/student/ui/src-tauri`, `apps/teacher/src-tauri`, `xtask`; pnpm paketlari `apps/student/ui`, `apps/teacher`, `packages/<nom>`, `extension`. `locales/` o’zgarsa `linor-core` o’zgargan hisoblanadi. Ildizdagi `Cargo.toml`, `Cargo.lock`, `package.json` yoki `pnpm-lock.yaml` o’zgargan bo'lsa, tez rejim o’rniga to’liq rejim bajariladi. Tez rejim buyruqlari: `cargo fmt --all`; `cargo check --workspace --all-targets`; har o’zgargan cargo paketi uchun `cargo clippy -p <paket> --all-targets -- -D warnings` va `cargo test -p <paket>`; har o’zgargan pnpm paketi uchun `pnpm --filter <paket> lint`, `pnpm --filter <paket> typecheck`, `pnpm --filter <paket> test`. Ikkala rejimda `pnpm` buyruqlari faqat tegishli `package.json` mavjud bo'lsa bajariladi; Tauri ilovasining `dist` papkasi yo’q bo'lsa, Rust tekshiruvlaridan oldin `pnpm --filter <paket> build` bajariladi.
10. `.gitignore` yaratiladi: `target/`, `node_modules/`, `dist/`, `*.lnrkey`, `release_sk*`, `.env`.
11. Odam C.6 dagi ikkita virtual mashinani tayyorlaydi va `clean` snapshot oladi.

**Tekshiruv.**

- `scripts/check.ps1` xatosiz tugaydi.
- `cargo xtask gen-ts` `not implemented yet` deb chiqadi.
- Ikkala VM ishlab chiqish kompyuteridan `ping` bilan ko'rinadi.

### Stage 0.2 — iroh sinovi

**Maqsad:** E.1 dagi endpoint sozlamasi tanlangan iroh versiyasida aynan ishlashini tasdiqlash.

1. `spikes/iroh-lan` loyihasi yaratiladi. Bog'liqliklar: `iroh` (B.7), `tokio`, `anyhow`, `clap`, `serde_json`, `hex`.
2. `server --port <p> --key <hex>` buyrug'i: endpoint E.1 dagi "Agent `ep_lan`" qatori bo'yicha quriladi. ALPN `linor/spike/1` ro'yxatdan o'tkaziladi. Har ulanishda masofaviy `EndpointId` chop etiladi. Har oqimda E.3 freymidagi JSON o'qiladi va o'zgarishsiz qaytariladi.
3. `client --addr <ip:port> --peer <hex> --key <hex>` buyrug'i: endpoint "O'qituvchi `ep_lan`" qatori bo'yicha quriladi. Manzil `EndpointAddr::new(peer).with_ip_addr(addr)` bilan beriladi. 100 ta so'rov ketma-ket, har biri yangi oqimda yuboriladi; o'rtacha va eng uzun vaqt chop etiladi.
4. `keygen` buyrug'i: 32 baytli tasodifiy seed yaratadi, seed va ochiq kalitni hex ko'rinishida chop etadi.
5. Salbiy sinov A: mijoz to'g'ri IP'ga, lekin boshqa `--peer` bilan ulanadi. Ulanish rad etilishi kerak.
6. Salbiy sinov B: server jarayonida xuddi shu kalit bilan ikkinchi endpoint 47800 portida ochiladi. Ikkalasi bir jarayonda birga ishlashi kerak.
7. Uzilish sinovi: transport sozlamasida bo'sh turish chegarasi 10 soniya, keep-alive 3 soniya qilib qo'yiladi. Ulanish ochiq paytda serverning tarmoq adapteri o'chiriladi; mijoz xatoni necha soniyada olishi o'lchanadi.
8. Sinov ikki mashina orasida bajariladi: ishlab chiqish kompyuteri va `LINOR-S1`.
9. Hisobot `docs/spikes/iroh.md`: ishlatilgan iroh versiyasi, har builder chaqiruvining aniq nomi, yoqilgan xususiyatlar, o'lchangan vaqtlar. Natija kalitlari: `iroh_version`, `direct_ok`, `wrong_peer_rejected`, `two_endpoints_ok`, `disconnect_detect_s`.
10. Aniqlangan iroh versiyasi `docs/DECISIONS.md`ga yoziladi. Keyingi hamma `Cargo.toml`da iroh aynan shu versiya bilan (`=x.y.z`) yoziladi.

**Tekshiruv.**

- LAN'da o'rtacha so'rov vaqti 5 ms dan kam.
- `wrong_peer_rejected` va `two_endpoints_ok` qiymati `yes`.
- `disconnect_detect_s` 15 dan kichik.

### Stage 0.3 — Windows service va sessiya sinovi

**Maqsad:** SYSTEM service foydalanuvchi sessiyasida ikki xil jarayon ishga tushira olishini va pipe huquqlari B.3 dagidek ishlashini tasdiqlash.

1. `spikes/svc-session` loyihasi yaratiladi. Buyruqlar: `install`, `uninstall`, `run`, `child --role helper`, `child --role ui`.
2. `install` `LinorSpike` nomli service'ni LocalSystem akkaunti bilan, avtomatik ishga tushish turi bilan ro'yxatdan o'tkazadi. `run` service'ning asosiy funksiyasi (`windows-service` crate'i).
3. Service har 2 soniyada `WTSGetActiveConsoleSessionId` chaqiradi. `WTSQueryUserToken` muvaffaqiyatli bo'lsa, sessiyada foydalanuvchi bor deb hisoblanadi va ikkala bola jarayon bir martadan ishga tushiriladi. Jarayon tugasa, qayta ishga tushiriladi.
4. Helper'ni ishga tushirish: service o'z tokenini `OpenProcessToken` bilan oladi, `DuplicateTokenEx` bilan birlamchi token yasaydi, `SetTokenInformation(TokenSessionId)` bilan sessiya raqamini qo'yadi va `CreateProcessAsUserW` chaqiradi. `lpDesktop` qiymati `winsta0\default`.
5. UI'ni ishga tushirish: `WTSQueryUserToken` tokeni `DuplicateTokenEx` bilan nusxalanadi, `CreateEnvironmentBlock` bilan muhit bloki olinadi, `CreateProcessAsUserW` `CREATE_UNICODE_ENVIRONMENT` bayrog'i bilan chaqiriladi.
6. Service B.3 dagi `linor-helper` va `linor-ui` pipe'larini shu SDDL bilan ochadi. Har bola o'z pipe'iga ulanadi va E.7 dagi `ready` xabarini yuboradi. Service uni logga yozadi.
7. Har bola o'z log fayliga foydalanuvchi nomini (`GetUserNameW`), sessiya raqamini va SYSTEM ekan-emasligini yozadi.
8. Salbiy sinov: `Student` akkauntidan qo'lda ishga tushirilgan `child --role ui` jarayoni `linor-helper` pipe'iga ulanishga urinadi. Kirish rad etilishi kerak.
9. Uchta holat sinaladi: tizimdan chiqib qayta kirish; avtologon bilan qayta yuklash; foydalanuvchi kirmagan holat (kirish ekrani).
10. Hisobot `docs/spikes/svc-session.md`. Natija kalitlari: `helper_as_system_ok`, `ui_as_user_ok`, `pipe_acl_ok`, `relogin_ok`.

**Tekshiruv.**

- Helper logida foydalanuvchi `SYSTEM`, sessiya raqami 0 emas.
- UI logida foydalanuvchi `Student`.
- To'rtta natija kalitining hammasi `yes`.

### Stage 0.4 — Qulflash va Keyboard Filter sinovi

**Maqsad:** alohida desktop bilan qulflash va Keyboard Filter qoidalari oddiy foydalanuvchi uchun ishlashini tasdiqlash.

1. Odam `LINOR-S1`da buyruqni bajaradi: `Dism /online /Enable-Feature /FeatureName:Client-KeyboardFilter`, keyin qayta yuklaydi.
2. Stage 0.3 dagi helper kengaytiriladi: pipe orqali `{"t":"lock","on":true,"title":"...","text":"..."}` xabarini qabul qiladi.
3. Qulflash alohida oqimda bajariladi: `CreateDesktopW("LinorLock")`, `SetThreadDesktop`, asosiy monitorni to'liq qoplaydigan `WS_POPUP` oyna (qora fon, markazda oq matn), keyin `SwitchDesktop`.
4. Qulfni ochish: `SwitchDesktop` bilan `Default` desktopiga qaytiladi, oyna yo'q qilinadi, `CloseDesktop` chaqiriladi.
5. Qayta tiklash sikli: qulf yoqiq paytda har 250 ms da kirish desktopining nomi olinadi (`OpenInputDesktop`, `GetUserObjectInformationW` `UOI_NAME` bilan). Nom `LinorLock` ham, `Winlogon` ham bo'lmasa, `SwitchDesktop(LinorLock)` qayta chaqiriladi.
6. `scripts/kf.ps1` yoziladi. `list` funksiyasi `root\standardcimv2\embedded` nomlar fazosidagi barcha `WEKF_PredefinedKey` nusxalarini (`Id`, `Enabled`) JSON qilib chiqaradi. `set` funksiyasi berilgan `Id`ni yoqadi yoki o'chiradi. Skript service orqali SYSTEM nomidan bajariladi va bitta o'zgartirish necha ms olishi o'lchanadi.
7. `list` natijasi `docs/spikes/kf-ids.json`ga saqlanadi. `Ctrl+Alt+Del` kombinatsiyasining aniq `Id` satri yozib olinadi.
8. Registry: `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System` ichida `DisableLockWorkstation` = 1 (REG\_DWORD).
9. `Student` akkauntida qulf yoqiq holda quyidagilar sinaladi va natijasi jadvalga yoziladi: `Ctrl+Alt+Del`, `Win+L`, `Alt+Tab`, `Ctrl+Shift+Esc`, `Win`, `Alt+F4`, quvvat tugmasini qisqa bosish. Har biri ikki holatda: filtr kalitlari o'chiq va yoqiq.
10. Hisobot `docs/spikes/lock.md`. Natija kalitlari: `lock_desktop_ok`, `kf_ok`, `kf_toggle_ms`, `kf_cad_id`.

**Tekshiruv.**

- Qulf yoqiq paytda o'quvchi hech bir kombinatsiya bilan `Default` desktopini ko'ra olmaydi.
- Qulf ochilganda oldingi oynalar o'z joyida turadi.
- Administrator akkauntida filtr kalitlari ta'sir qilmasligi qayd etiladi.

### Stage 0.5 — Ekran olish sinovi

**Maqsad:** GDI bilan ekran olish tezligi va plitkali uzatish hajmini o'lchash.

1. Helper'ga `cap` xabari qo'shiladi. Ekran GDI bilan olinadi: `GetDC(NULL)`, `CreateCompatibleDC`, `CreateDIBSection` (32 bitli, yuqoridan pastga, BGRA), `BitBlt` `SRCCOPY | CAPTUREBLT` bayroqlari bilan.
2. Bitta kadrni olish vaqti 50 marta o'lchanadi, o'rtachasi yoziladi. O'lchov VM'da va odam tomonidan 1920x1080 ekranli haqiqiy sinf kompyuterida bajariladi.
3. Kadr `fast_image_resize` bilan 320 piksel kenglikka kichraytiriladi va `image` bilan sifat 60 da JPEG qilinadi. Vaqti va hajmi o'lchanadi, fayl `tmp\thumb.jpg` ga saqlanadi.
4. Plitka sinovi: kadr 128 pikselli plitkalarga bo'linadi, har plitkaning `xxh3_64` xeshi hisoblanadi. 1 soniya oraliq bilan olingan ikki kadr orasida o'zgargan plitkalar soni uch holatda sanaladi: bo'sh ish stoli, matn terish, video ko'rish.
5. O'zgargan plitkalar sifat 70 da JPEG qilinadi; umumiy hajm va vaqt o'lchanadi. Qo’shimcha o’lchov: ekranda matnli slayd (taqdimot sahifasi) ochiq turganda to’liq kadrning barcha plitkalari sifat 70 da JPEG qilinadi va umumiy hajmi yoziladi (`tile_full_bytes_slide`); bu son 4.7 dagi sinov chegarasini hisoblashda ishlatiladi.
6. To'rtta maxsus holatda nima olinishi qayd etiladi: `LinorLock` desktopi faol; UAC oynasi ochiq; video o'ynayapti; to'liq ekranli o'yin.
7. Hisobot `docs/spikes/capture.md`. Natija kalitlari: `capture_ms_1080p`, `thumb_ms`, `thumb_bytes`, `tiles_idle`, `tiles_typing`, `tiles_video`, `tile_frame_bytes_video`, `tile_full_bytes_slide`.

**Tekshiruv.**

- `tmp\thumb.jpg` ochilganda ish stoli aniq ko'rinadi.
- `capture_ms_1080p` 60 dan katta bo'lsa, `docs/DECISIONS.md`ga `screen_view_max_fps: 5` yoziladi; aks holda `10`.

### Stage 0.6 — UWF sinovi

**Maqsad:** UWF yoqilishi, istisno papkalar va qayta yuklash ishonchliligini haqiqiy Windows'da tekshirish. Bu Stage'ni odam bajaradi, model faqat skript yozadi.

1. Model `scripts/uwf-spike.ps1` yozadi: quyidagi har qadam alohida funksiya, har buyruqning chiqishi va chiqish kodi `C:\LinorSpike\uwf.log`ga yoziladi.
2. Odam `LINOR-S2`da snapshot oladi va funksiyani bajaradi: `Dism /online /Enable-Feature /FeatureName:Client-UnifiedWriteFilter`, keyin qayta yuklaydi.
3. Sozlash: `C:\ProgramData\Linor\Student` va `C:\LinorData` papkalari yaratiladi. Keyin `uwfmgr overlay set-type Disk`, `uwfmgr overlay set-size 8192`, `uwfmgr volume protect C:`, `uwfmgr file add-exclusion C:\ProgramData\Linor\Student`, `uwfmgr file add-exclusion C:\LinorData`, `uwfmgr filter enable`, keyin qayta yuklash.
4. Holatni o'qish: `Get-CimInstance -Namespace root\standardcimv2\embedded -ClassName <sinf> | ConvertTo-Json -Depth 4` buyrug'i `UWF_Filter`, `UWF_Volume`, `UWF_Overlay`, `UWF_OverlayConfig`, `UWF_Servicing` sinflari uchun bajariladi. Chiqishlar `docs/spikes/uwf-cim.json`ga saqlanadi.
5. Saqlanish sinovi: ish stolida, `C:\LinorData`da va `C:\ProgramData\Linor\Student`da bittadan fayl yaratiladi, keyin qayta yuklanadi. Ish stolidagi fayl yo'qolishi, qolgan ikkitasi turishi kerak.
6. Overlay sinovi: ish stoliga 2 GB li fayl yoziladi. Sarf oshgani 4-qadam bilan o'qiladi. Event Viewer'da `uwfvol` manbasining 1, 2, 3 raqamli hodisalari va ular yozilgan jurnal nomi qayd etiladi.
7. Ishonchlilik sinovi: UWF yoqiq holda ketma-ket 20 marta qayta yuklanadi (hisoblagich `C:\LinorData`da). Nechta yuklashda "Automatic Repair" ekrani chiqqani sanaladi.
8. 7-qadamda kamida bitta nosozlik bo'lsa, ikki tuzatish navbat bilan sinaladi (har biridan keyin yana 20 ta yuklash): avval muzlatilmagan holatda `bcdedit /set {default} bootstatuspolicy ignoreallfailures`; yordam bermasa `uwfmgr file add-exclusion C:\Windows\bootstat.dat`.
9. Eritish sinovi: `uwfmgr filter disable`, qayta yuklash, yozuv saqlanishini tekshirish. Shu eritilgan sessiyada keyingi qadam uchun bo’sh kalit yaratiladi: `reg add "HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU" /f`. Keyin `uwfmgr filter enable`, qayta yuklash.
10. Registry qiymatini diskka saqlash sinovi (muzlatilgan holatda): `reg add "HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU" /v NoAutoUpdate /t REG_DWORD /d 1 /f`, keyin `uwfmgr registry commit "HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU" NoAutoUpdate`; buyruqning chiqish kodi yoziladi. Qayta yuklashdan keyin `reg query "HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU" /v NoAutoUpdate` qiymatni ko’rsatsa, `registry_commit_ok` = `yes`, aks holda `no`. Oxirida qiymat olib tashlanadi: `uwfmgr registry commit-delete "HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU" NoAutoUpdate`, qayta yuklash; shundan keyin `reg query` qiymatni topmasligi kerak. Bu sinov 3.5 ning 6-pointidagi diskka saqlash qadami uchun.
11. Xizmat rejimi sinovi: `uwfmgr servicing enable`, qayta yuklash. Tizim yangilanishlarni o'rnatib, o'zi himoyalangan holatga qaytishi kuzatiladi.
12. Hisobot `docs/spikes/uwf.md`. Natija kalitlari: `uwf_ok`, `boot_fix` (`none`, `bootstatuspolicy`, `bootstat_exclusion` yoki `unresolved`), `registry_commit_ok`, `servicing_ok`, `uwfvol_log_name`.

**Tekshiruv.**

- 5-qadam kutilgan natijani beradi.
- 20 ta yuklashda nosozlik yo'q, yoki `boot_fix` `unresolved` emas.
- `uwf-cim.json`da har sinfning xususiyat nomlari bor.

### Stage 0.7 — DNS sinovi

**Maqsad:** mahalliy DNS proksi, adapter sozlamasi, xavfsiz qidiruv va firewall usulini tekshirish.

1. `spikes/dns` loyihasi yaratiladi. Dastur `127.0.0.1:53` va `[::1]:53` da UDP va TCP tinglaydi. Har so'rovni `--upstream <ip>` ga uzatadi. `blocked.test` va `--block <host>` bilan berilgan nomlar uchun F.4 dagi blok javobini qaytaradi. Har so'rovning nomi va turi logga yoziladi.
2. Dastur administrator nomidan ishga tushiriladi. 53-port band bo'lsa, uni band qilgan jarayon `netstat -abno` bilan aniqlanadi va yozib olinadi.
3. `scripts/dns-set.ps1` yoziladi. `save` funksiyasi har faol adapterning IPv4 va IPv6 DNS serverlarini JSON faylga saqlaydi. `apply` funksiyasi ularni `Set-DnsClientServerAddress` bilan `127.0.0.1` va `::1` ga o'zgartiradi. `restore` funksiyasi saqlangan holatni qaytaradi.
4. `apply`dan keyin registry'dagi `HKLM\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\{GUID}\DhcpNameServer` qiymati o'qiladi. Unda DHCP bergan DNS manzili saqlanib qolgani tekshiriladi, `ipconfig /renew`dan keyin ham.
5. Chrome va Edge'da (`Student` akkaunti) bloklangan nom ochilmasligi, boshqa saytlar ochilishi tekshiriladi.
6. Brauzerda "Secure DNS" qo'lda yoqiladi va bloklangan nom yana sinaladi. Natija yoziladi (kutilgani: blok chetlab o'tiladi).
7. Xavfsiz qidiruv: dasturga `--map <host>=<maqsad>` parametri qo'shiladi va F.4 jadvalidagi har qator sinaladi. Odam har qidiruv tizimida filtr ishlaganini ko'z bilan tekshiradi.
8. Proksi to'xtatiladi: saytlar ochilmasligi kerak. Keyin `restore` bajariladi.
9. Firewall sinovi: `New-NetFirewallRule -DisplayName "Linor Block DNS" -Direction Outbound -Action Block -Protocol UDP -RemotePort 53 -LocalPort @('1-52999','53016-65535')` va xuddi shunday TCP qoidasi yaratiladi. Proksi upstream'ga 53000–53015 manba portlaridan yuboradigan qilinadi. Tekshiriladi: `nslookup example.com 8.8.8.8` ishlamaydi; proksi orqali nomlar ochiladi; `127.0.0.1:53` ga so'rovlar o'tadi. Oxirida qoidalar o'chiriladi.
10. Hisobot `docs/spikes/dns.md`. Natija kalitlari: `port53_free`, `dhcp_dns_readable`, `doh_bypasses`, `safesearch_google_ok`, `safesearch_bing_ok`, `safesearch_ddg_ok`, `safesearch_yandex_ok`, `youtube_restrict_ok`, `fw_dns_trick_ok`.

**Tekshiruv.**

- 5 va 8-qadamlar kutilgan natijani beradi.
- Sinovdan keyin VM'ning DNS sozlamasi asl holatida.

### Stage 0.8 — Tauri sinovi

**Maqsad:** o'quvchi UI'si service tomonidan foydalanuvchi tokeni bilan ishga tushishini, xotira sarfini va ikkilik ma'lumot uzatish tezligini o'lchash.

1. `spikes/tauri-ui` loyihasi `pnpm create tauri-app` bilan yaratiladi (React, TypeScript). Konfiguratsiyada boshlang'ich oyna yo'q (`windows` ro'yxati bo'sh).
2. Tray belgisi qo'shiladi. Har 5 soniyada u ikki rasm orasida almashadi. Tray menyusida "Xabar" bandi 400x200 o'lchamli, doim ustda turadigan kichik oyna ochadi; oyna yopilganda yo'q qilinadi.
3. Dastur Stage 0.3 dagi service orqali foydalanuvchi tokeni bilan ishga tushiriladi. Tekshiriladi: jarayon `Student` nomidan ishlaydi, tray belgisi ko'rinadi, WebView2 ma'lumot papkasi foydalanuvchining `%LOCALAPPDATA%` papkasida.
4. Xotira o'lchovi: dasturning barcha jarayonlari egallagan xotira ikki holatda yoziladi: oynasiz va bitta oyna ochiq.
5. Ikkilik uzatish sinovi: backend `tauri::ipc::Channel` orqali 200 ta 100 KB li xabar yuboradi. Frontend har xabardagi JPEG'ni `createImageBitmap` bilan ochib `canvas`ga chizadi. MB/s va protsessor yuklamasi o'lchanadi. Xom bayt uzatish ishlamasa, base64 satr bilan takrorlanadi.
6. Mikrofon sinovi: oynada `navigator.mediaDevices.getUserMedia({audio:true})` va `AudioEncoder` (`codec: "opus"`) mavjudligi tekshiriladi.
7. Hisobot `docs/spikes/tauri.md`. Natija kalitlari: `ui_ram_no_window_mb`, `ui_ram_one_window_mb`, `channel_mode` (`raw` yoki `base64`), `channel_mbps`, `webcodecs_audio_ok`.

**Tekshiruv.**

- `ui_ram_no_window_mb` 40 dan kichik.
- `channel_mbps` 20 dan katta.

### Stage 0.9 — Xulosa va zaxira yo'llar

**Maqsad:** sinov natijalarini bitta jadvalga yig'ish va har salbiy natijaning oqibatini belgilash.

1. `docs/DECISIONS.md`ga "Phase 0 natijalari" jadvali yoziladi: barcha hisobotlardagi natija kalitlari va qiymatlari.
2. Quyidagi jadval bo'yicha har `no` qiymat uchun oqibat `docs/DECISIONS.md`ga alohida qator bo'lib yoziladi.
3. `direct_ok`, `helper_as_system_ok` yoki `ui_as_user_ok` `no` bo'lsa, Phase 1 boshlanmaydi: `docs/BLOCKERS.md`ga yoziladi va ish to'xtaydi.

| Natija | `no` bo'lsa nima o'zgaradi |
| --- | --- |
| `lock_desktop_ok` | 1.5 da qulflash oynasi `Default` desktopida to'liq ekranli, doim ustda turadigan oyna bo'ladi |
| `kf_ok` | Keyboard Filter qadamlari o'tkazib yuboriladi; qulf faqat desktop almashtirish bilan ishlaydi |
| `uwf_ok` | Stage 3.4–3.8 bajarilmaydi, to'siq yoziladi |
| `registry_commit_ok` | `consts.rs`da `UWF_REGISTRY_COMMIT` = `false`: 3.5 ning 6-pointidagi diskka saqlash qadami bajarilmaydi; xizmat oynasidan keyin muzlatish profilining ikki registry qiymati har yuklashda overlay’ga yoziladi |
| `servicing_ok` | Stage 3.8 o'tkazib yuboriladi |
| `port53_free` | Stage 2.3 dan oldin to'siq yoziladi: band qilgan jarayon nomi bilan |
| `dhcp_dns_readable` | 2.4 da upstream sifatida faqat saqlangan asl DNS va shlyuz manzili ishlatiladi |
| `safesearch_yandex_ok` | F.4 jadvalidagi Yandex qatori qo'llanilmaydi |
| `fw_dns_trick_ok` | 5.7 da `Linor Block DNS` qoidasi yaratilmaydi |
| `channel_mode` = `base64` | 4.3 da plitka freymlari frontend'ga base64 satr bo'lib uzatiladi |
| `webcodecs_audio_ok` | Stage 6.7 o'tkazib yuboriladi |

**Phase 0 chiqish sharti.** Sakkizta hisobot yozilgan, natijalar jadvali to'liq, to'xtatuvchi to'siq yo'q. Bu Phase'da dars sinovi yo'q.

## Phase 1 — Poydevor va qulflash

Bu Phase oxirida admin tashkilot va xona yaratadi, o’quvchi kompyuterlarini tasdiqlaydi; o’qituvchi LAN’da kim onlayn ekanini ko’radi, ekranlarni qulflaydi, xabar yuboradi va kompyuterlarni o’chiradi.

**Natija:** `linor-student-setup.exe` va Linor Teacher o’rnatuvchisi, versiya `0.1.0`. **Kirish sharti:** Phase 0 chiqish sharti bajarilgan.

**Windows API qoidasi (hamma Phase uchun).** Bu rejada nomi keltirilgan har Win32 funksiya (`CreateDesktopW`, `SendInput`, `TerminateProcess` va boshqalar) faqat `linor-win` crate’ida, xavfsiz o’rama funksiya ichida chaqiriladi (A.4 ning 2-bandi). Boshqa crate’lar shu o’ramalarni ishlatadi. Point matnida modul nomi berilmagan bo’lsa, o’rama `linor-win` ichida mavzusiga mos modulga qo’yiladi: `lock`, `window`, `process`, `input`, `clipboard`, `audio`, `dpapi`, `registry`, `firewall`.

### Stage 1.1 — `linor-core`: turlar, imzo, protokol

**Maqsad:** hamma dasturlar ishlatadigan turlar, imzolangan hujjatlar va ruxsatnoma tekshiruvi.

1. Modullar yaratiladi: `consts`, `time`, `error`, `crypto`, `doc`, `permit`, `proto`, `state`, `i18n`.
2. `consts.rs`: B.2–B.6 dagi har konstanta aynan o’sha nom bilan e’lon qilinadi. ALPN’lar `&[u8]` turida: `ALPN_SESSION`, `ALPN_ADMIN`, `ALPN_PEER`. `build.rs` kompilyatsiya vaqtini `OUT_DIR/build_time.rs` fayliga `pub const BUILD_TIME_MS: i64 = <son>;` qatori qilib yozadi; `consts.rs` uni `include!` bilan oladi.
3. `time.rs`: `now_ms() -> i64`; `Clock` trait’i va ikki amalga oshirish: `SystemClock` va `FakeClock` (testlar uchun, vaqt qo’lda suriladi).
4. `crypto.rs`: `KeyPair` (`generate`, `from_seed_hex`, `seed_hex`, `public`, `sign`); `Pk` turi (64 ta kichik hex belgi, yaratilganda tekshiriladi); `verify(pk, bytes, sig) -> bool`; `sha256_hex`; `org_hash(pk)` (E.2 dagi `org` maydoni); `derive_key(password, salt, m_kib, t, p) -> [u8; 32]`; `seal(key, aad, plaintext)` va `open(key, aad, nonce, ct)`.
5. `doc.rs`: `SignedDoc` va `DocKind` D.2 bo’yicha. `sign_doc(kind, payload, keypair, chain)`: payload bir marta `serde_json::to_vec` bilan baytga aylantiriladi; aynan shu baytlar ham imzolanadi, ham `payload_b64`ga yoziladi. `verify_sig()` va `payload::<T>()`.
6. Payload turlari: `RoomDoc`, `PermitDoc`, `MembershipDoc`, `Role` (D.3). Ixtiyoriy maydonlarda `#[serde(default)]`; noma’lum maydon xato bermaydi.
7. `permit.rs`: `verify_permit` D.4 dagi qadamlar tartibida; `PermitError` variantlari D.4 dagi kodlarga teng. `check_admin_signed(doc, org_pk, now_ms, revoked)` va `check_teacher_signed(...)` D.3 bo’yicha.
8. `proto.rs`: `Request`, `Response`, `ErrCode` (E.3, E.4). Phase 1 buyruqlarining turlari: `HelloArgs`, `HelloData`, `LessonState`, `StatusData`, `LessonClaimArgs`, `LessonIdArgs`, `LockSetArgs`, `MsgShowArgs`, `PowerArgs`, `MembershipPutArgs`, `AgentRenameArgs`. Topish xabarlari `Probe` va `Here` (E.2). Pipe xabarlari `HelperMsg` va `UiMsg`: `#[serde(tag = "t")]` bilan enum, hozircha E.7 ning Phase 1 qatorlari.
9. `state.rs`: `atomic_write(path, bytes)` (B.3 qoidasi) va `read_json_opt::<T>(path) -> Result<Option<T>>`.
10. `i18n.rs`: F.6 ning 5-bandi.
11. TypeScript eksport: `proto` va payload turlariga `ts_rs::TS` derive qilinadi. `i64` vaqt maydonlariga `#[ts(type = "number")]` qo’yiladi. `cargo xtask gen-ts` turlarni `packages/proto-ts/src/generated/` ga yozadi. `packages/proto-ts/package.json` (nomi `@linor/proto`) va hamma turni qayta eksport qiladigan `src/index.ts` yaratiladi.
12. Testlar: imzolash va tekshirish; payload’ning bitta bayti o’zgarsa imzo o’tmaydi; `v` = 2 rad etiladi; noma’lum maydon e’tiborga olinmaydi; D.4 ning har qadami uchun alohida test (jami 8 ta); `open` noto’g’ri kalit bilan xato beradi; F.6 ning 8-bandi.

**Tekshiruv.**

- `cargo test -p linor-core` o’tadi.
- `cargo xtask gen-ts` ikki marta ketma-ket bajarilganda `git status` o’zgarish ko’rsatmaydi.

### Stage 1.2 — `linor-net`: freyming, RPC, endpoint, topish

**Maqsad:** iroh ustidagi so’rov-javob qatlami va LAN’da topish.

1. `frame.rs`: `write_json`, `read_json`, `write_bin`, `read_bin` (E.3 ning 2 va 3-bandlari). Xato turlari: `TooLarge`, `Eof`, `Io`, `Json`. Funksiyalar istalgan `AsyncRead` va `AsyncWrite` bilan ishlaydi.
2. `endpoint.rs`: `build_lan_endpoint(seed, port)` E.1 bo’yicha; bo’sh turish chegarasi 10 soniya, keep-alive 3 soniya. Aniq chaqiruvlar `docs/spikes/iroh.md`dan olinadi. `lan_addr(pk, socket_addr) -> EndpointAddr`.
3. `rpc.rs`, mijoz: `RpcClient::call(op, args) -> Result<D, RpcError>` yangi oqim ochadi, so’rovni yozadi, yozish tomonini yopadi, javobni o’qiydi; chegara `RPC_TIMEOUT_MS`. `RpcError` variantlari: `Remote { code, msg, extra }`, `Timeout`, `Transport`. `open_stream(op, args)` javobni o’qigach oqimning ikkala tomonini chaqiruvchiga qaytaradi (oqim va yuklash buyruqlari uchun).
4. `rpc.rs`, server: `serve(endpoint, alpns, on_conn)` har qabul qilingan ulanish uchun `on_conn(connection, alpn)`ni alohida vazifada chaqiradi. `next_request(connection)` keyingi oqimni qabul qilib, undagi so’rovni o’qiydi va `(Request, SendStream, RecvStream)` qaytaradi. `reply_ok(send, id, data)` va `reply_err(send, id, code, msg)`.
5. `discovery.rs`: `DiscoveryResponder::spawn(bind_addr, state_fn)` E.2 ning 2–4-bandlari bo’yicha; `state_fn` har so’rovda joriy `Here` ma’lumoti va `org_pk`ni beradi. `DiscoveryClient`: `probe(org_hash, targets)` va E.2 ning 5-bandi bo’yicha tekshirilgan javoblar oqimi: `(Here, manba IP)`.
6. Integratsiya testi: bitta jarayonda `127.0.0.1`da ikkita endpoint. Server `linor/session/1` uchun aks-sado handler’ini ro’yxatdan o’tkazadi. Tekshiriladi: so’rov va javob; noma’lum `op` uchun `unsupported`; chegaradan katta freym rad etiladi; javob kelmasa `Timeout`.
7. Topish testi (loopback, tasodifiy port): mos `org`ga javob keladi; mos kelmaganiga kelmaydi; `unpaired` holatdagi javobchi har kimga javob beradi; bitta manbaga sekundiga 5 tadan ortiq javob berilmaydi.
8. C.4 ga qo’shimcha: faqat ishlab chiqish uchun `cargo xtask dev` buyruqlari. `dev org-new --out <papka>` tashkilot kaliti, o’qituvchi kaliti, ruxsatnoma va xona hujjatini to’rtta faylga yozadi. `dev membership --org <papka> --agent <pk> --name <nom>` a’zolik hujjatini chop etadi. `dev call --org <papka> --addr <ip:port> --agent <pk> --alpn <session|admin> --op <nom> --args <json>` avval `hello` yuboradi, keyin so’ralgan buyruqni; javobni chop etadi.

**Tekshiruv.**

- `cargo test -p linor-net` o’tadi.
- `cargo xtask dev org-new --out target/dev-org` to’rtta fayl yaratadi.

### Stage 1.3 — Launcher, agent skeleti va holat fayllari

**Maqsad:** SYSTEM nomidan ishlaydigan, o’zi qayta tiklanadigan agent jarayoni.

1. Workspace’ga `apps/student/launcher` (`linor-launcher`) va `apps/student/agent` (`linor-agent`) qo’shiladi. Agent mantig’i `src/lib.rs`da, `main.rs` faqat ishga tushiradi.
2. `linor-win::proc::run_hidden(exe, args, timeout)` jarayonni `CREATE_NO_WINDOW` bilan ishga tushiradi va `CmdOutput { code, stdout, stderr }` qaytaradi.
3. `linor-win::paths`: `install_dir()` va `data_dir()` B.3 dagi registry qiymatlaridan, bo’lmasa B.3 dagi standart yo’llardan oladi. `LINOR_DATA_DIR` muhit o’zgaruvchisi berilgan bo’lsa, u ustun turadi (ishlab chiqish uchun).
4. `ensure_data_dirs()` B.3 jadvalidagi papkalarni yaratadi va ACL’ni `icacls.exe` bilan qo’yadi: `icacls <DATA_DIR> /inheritance:r /grant:r "*S-1-5-18:(OI)(CI)F" "*S-1-5-32-544:(OI)(CI)F"`, keyin `icacls <DATA_DIR>\bin /grant "*S-1-5-32-545:(OI)(CI)RX"`.
5. Launcher buyruqlari: `service`, `install-service`, `remove-service`, `version`. `install-service` B.2 dagi nom bilan, avtomatik ishga tushadigan, LocalSystem akkauntli service yaratadi va `sc.exe failure LinorAgent reset= 86400 actions= restart/5000/restart/5000/restart/5000` buyrug’ini bajaradi.
6. `service` rejimi: `windows-service` bilan `Stop` va `Shutdown` boshqaruvlari qabul qilinadi. Launcher `Global\LinorAgentStop` hodisasini (qo’lda tiklanadigan) yaratadi, `current.txt`ni o’qiydi va `bin\<versiya>\linor-agent.exe`ni bola jarayon qilib ishga tushiradi. Log: `logs\launcher.log`.
7. Qayta ishga tushirish: agent tugasa, launcher 1, 2, 5, 10, 30 soniya kutib qayta ishga tushiradi (keyin har safar 30). Agent 60 soniyadan ko’p ishlagan bo’lsa, kutish yana 1 soniyadan boshlanadi. Chiqish kodi 75 bo’lsa, kutmasdan qayta ishga tushiriladi.
8. To’xtatish: launcher hodisani o’rnatadi, bolani 10 soniya kutadi, tugamasa `TerminateProcess` chaqiradi, keyin `SERVICE_STOPPED` holatini bildiradi.
9. `linor-store`: `Db::open(path)` F.5 dagi PRAGMA’larni qo’yadi va sxema yo’q bo’lsa yaratadi. Funksiyalar: `log_event(kind, host, detail)` (F.5 ning 4-bandidagi navbat orqali), `events_after(after_id, limit)`, `meta_get`, `meta_set`, `prune(retention_days)`. Testlar vaqtinchalik papkada bajariladi (`std::env::temp_dir()` va UUID).
10. Agent ishga tushishi, shu tartibda: log (`logs\agent.log`, 14 kun; `--console` bayrog’i bilan stdout’ga ham); `ensure_data_dirs()`; baza ochiladi; `identity.key` o’qiladi, yo’q bo’lsa D.1 bo’yicha yaratiladi (logga faqat ochiq kalit yoziladi); `room.json` va `membership.json` o’qiladi, imzolari tekshiriladi va D.5 bo’yicha holat aniqlanadi; `boot` hodisasi yoziladi.
11. Buzilgan holat fayli: `room.json` yoki `membership.json` o’qilmasa yoki imzosi o’tmasa, fayl `<nom>.bad` deb qayta nomlanadi, logga xato yoziladi va fayl yo’q deb hisoblanadi.
12. Umumiy holat: `AppState` strukturasi `Arc` ichida: `identity`, `agent_state`, `room`, `membership`, `lesson`, `db`, `shutdown` (`tokio::sync::watch<bool>`). Alohida oqim `Global\LinorAgentStop` hodisasini kutadi va `shutdown`ni `true` qiladi; barcha vazifalar 5 soniya ichida tugaydi.
13. Testlar: holatni aniqlash funksiyasi (uchta holat va buzilgan fayl); launcher’ning kutish vaqtini hisoblaydigan sof funksiya.

**Tekshiruv** (`LINOR-S1`, administrator).

- `linor-launcher.exe install-service` va `sc start LinorAgent`dan keyin `linor-agent.exe` SYSTEM nomidan, 0-sessiyada ishlaydi.
- `Student` akkauntidan `type C:\ProgramData\Linor\Student\state\identity.key` “Access is denied” beradi.
- Agent jarayoni Task Manager’dan o’chirilsa, 2 soniya ichida qayta paydo bo’ladi.
- `sc stop LinorAgent` 10 soniya ichida ikkala jarayonni to’xtatadi.

### Stage 1.4 — Agent tarmoq qismi: ulanish, dars, a’zolik

**Maqsad:** agent faqat tekshirilgan ulanishdan buyruq oladi va xonani bitta o’qituvchiga band qiladi.

1. Topish javobchisi har uchala holatda ishlaydi (E.2). `pc_name`: bazadagi `meta.pc_name`, bo’lmasa `COMPUTERNAME` muhit o’zgaruvchisi.
2. `ep_lan` holat `unpaired` bo’lmaganda ochiladi (E.1). `unpaired`dan chiqish faqat service qayta ishga tushganda yuz beradi; `pending`dan `active`ga o’tish jarayon ichida, qayta ishga tushirishsiz bajariladi.
3. Ulanishni qabul qilish D.6 ning sakkizta qoidasi bo’yicha. `via` Phase 1 da har doim `Lan`. `revoked` ro’yxati Phase 2 gacha bo’sh.
4. Buyruqlar jadvali: `OPS` nomli statik ro’yxat, har yozuvi `{ alpn, op, role, owner, net, min_state }`. U E.5 jadvallaridan ko’chiriladi; hozir faqat Phase 1 qatorlari. Dispetcher tekshiruvlarni shu tartibda bajaradi va birinchi o’tmaganida to’xtaydi: `op` shu ALPN’da bor (`unsupported`); agent holati yetarli (`not_paired`); rol yetarli (`forbidden`); `via` ruxsat etilgan (`lan_only`); dars egasi sharti (`not_owner`); `args` to’g’ri o’qiladi (`bad_request`).
5. Dars qoidalari. Dars holati faqat xotirada turadi: `lesson_id`, `owner_pk`, `owner_name`, tugash vaqti (`Instant`). `owner_name` har doim ruxsatnomadagi `holder_name`dan olinadi; `args.owner_name` e’tiborga olinmaydi.
   - `lesson.claim`, dars yo’q yoki muddati o’tgan: yangi dars yaratiladi, muddati `LESSON_TTL_MS`; `lesson_start` logga yoziladi.
   - `lesson.claim`, dars bor va egasi chaqiruvchi: `lesson_id` yangisiga almashtiriladi, muddat yangilanadi.
   - `lesson.claim`, dars bor va egasi boshqa: `force` `true` va chaqiruvchida `admin` roli bo’lsa, eski dars `takeover` sababi bilan tugatiladi va yangisi yaratiladi; aks holda `busy` (`owner_name` va `until_ms` bilan).
   - `lesson.renew`: dars bor, `lesson_id` va egasi mos bo’lsa muddat yangilanadi; dars yo’q bo’lsa `not_found`; egasi boshqa bo’lsa `not_owner`.
   - `lesson.release`: faqat egasi chaqira oladi; dars `release` sababi bilan tugatiladi.
   - Har 1 soniyada muddat tekshiriladi; o’tgan bo’lsa dars `expired` sababi bilan tugatiladi.
6. `end_lesson(reason)` funksiyasi darsni tugatishning yagona joyi. Phase 1 da u qulfni ochadi (1.5), tray holatini `normal` qiladi va `lesson_end`ni logga yozadi. Keyingi Phase’lar shu funksiyaga qadam qo’shadi.
7. `hello`: E.5 dagi maydonlar; `caps` = `["lock"]`. `status.get`: E.5 dagi maydonlar va standart qiymatlar; `user` va `locked` 1.5 dan keyin haqiqiy qiymat oladi.
8. `membership.put`: `check_admin_signed` o’tishi, `room_id` va `agent_pk` agentning o’zinikiga teng bo’lishi shart. Keyin `membership.json` atomik yoziladi, `meta.pc_name` hujjatdagi nomga o’rnatiladi, holat `active` bo’ladi. `agent.rename`: nom E.5 dagi qoidaga mos bo’lsa `meta.pc_name` yangilanadi.
9. Ulanishlar chegarasi 16 (E.1 ning 6-bandi).
10. Integratsiya testlari (`apps/student/agent/tests/`): agent yadrosi vaqtinchalik papka va loopback endpoint bilan test ichida ishga tushadi; dars muddati test uchun 300 ms qilib beriladi. Holatlar: `hello`siz buyruq; boshqa tashkilot ruxsatnomasi; muddati o’tgan ruxsatnoma; `pending` holatda `lock.set` (`not_paired`); o’qituvchi rolida `membership.put` (`forbidden`); egallash, `busy`, majburiy egallash, yangilash, bo’shatish, muddat o’tishi; 10 ta xato `hello`dan keyin bloklanish.

**Tekshiruv.**

- `cargo test -p linor-agent` o’tadi.
- VM’da `dev org-new` yaratgan xona hujjati `state\room.json`ga qo’lda qo’yiladi va service qayta ishga tushiriladi; `cargo xtask dev call ... --op status.get` javob qaytaradi, `hello` javobida `state` `pending`.
- `dev membership` hujjati `--alpn admin --op membership.put` bilan yuborilgach, keyingi `hello` javobida `state` `active`.

### Stage 1.5 — Helper, qulflash, xabar va quvvat

**Maqsad:** o’qituvchi buyrug’i bilan ekran 1 soniya ichida qulflanadi va o’quvchi uni chetlab o’ta olmaydi.

1. Workspace’ga `apps/student/helper` (`linor-helper`) qo’shiladi.
2. `linor-win::session`: `active_session()` (`id` va `user` yoki hech narsa), `spawn_as_system_in_session(exe, args, session)`, `spawn_as_user(exe, args, session)`, `logoff(session)`. Amalga oshirish `docs/spikes/svc-session.md`dagi tasdiqlangan chaqiruvlar bo’yicha.
3. `linor-win::pipe`. Server tomoni: `PipeServer::create(name, sddl)` pipe’ni birinchi nusxa bayrog’i bilan ochadi va masofaviy mijozlarni rad etadi; nom allaqachon band bo’lsa xato qaytaradi. `accept()` ulangan nusxani qaytaradi va shu zahoti yangi tinglovchi nusxa ochadi, shunda nomda doim kamida bitta tinglovchi nusxa turadi. `client_pid(pipe)` va `client_exe_path(pipe)` (`GetNamedPipeClientProcessId`, `QueryFullProcessImageNameW`). Mijoz tomoni: `PipeClient::connect(name)` pipe’ni `CreateFileW` bilan ochadi: kirish huquqi `FILE_GENERIC_READ | FILE_WRITE_DATA | FILE_WRITE_ATTRIBUTES` (`0x12018b`; `GENERIC_WRITE` so’ralmaydi, aks holda B.3 dagi SDDL ulanishni rad etadi), bayroqlar `SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION`. Asinxron mijozda handle `FILE_FLAG_OVERLAPPED` bilan ochiladi va `tokio`ning `NamedPipeClient::from_raw_handle` funksiyasi orqali o’raladi, chunki `ClientOptions` faqat `GENERIC_READ` va `GENERIC_WRITE`ni so’ray oladi. Qolgan funksiyalar: `server_session_id(pipe)` (`GetNamedPipeServerSessionId`), `server_pid(pipe)` (`GetNamedPipeServerProcessId`), `process_is_system(pid)` va `process_exe_path(pid)`. Test: `IU` uchun `0x12018b` berilgan pipe’ga mijoz ulanadi, o’qiydi va yozadi.
4. Nazoratchi vazifa har 2 soniyada ishlaydi. Faol sessiyada foydalanuvchi bo’lsa, shu sessiya uchun helper va UI jarayonlari ishlayotganini ta’minlaydi: yo’q bo’lsa ishga tushiradi, eski sessiyanikini o’chiradi. Foydalanuvchi bo’lmasa ikkalasini o’chiradi. Fayllar agentning o’zi turgan `bin\<versiya>\` papkasidan olinadi. UI fayli hali yo’q bo’lsa (1.6 gacha), u o’tkazib yuboriladi.
5. Agent har ishga tushganda `linor-helper` va `linor-ui` pipe’lari uchun tasodifiy qo’shimchali nom yaratadi (B.3) va ularni B.3 dagi SDDL bilan ochadi. Nom helper va UI’ga ishga tushirilganda `--pipe <to'liq nom>` argumenti bilan beriladi. Agent mijozni faqat ikki shart birga bajarilganda qabul qiladi: mijozning PID’i agentning o’zi shu rol uchun ishga tushirgan jarayon PID’iga teng; mijozning fayl yo’li kutilgan yo’lga teng. Aks holda ulanish darhol uziladi va mavjud ulanishga ta’sir qilmaydi. Har pipe bir vaqtda bitta mijozga xizmat qiladi: tekshiruvdan o’tgan yangi ulanish eskisini almashtiradi.
6. Mijoz tomonidagi tekshiruv. Helper va UI pipe’ga ulangach serverni tekshiradi: `server_session_id` 0 bo’lishi shart (oddiy foydalanuvchi 0-sessiyada jarayon yarata olmaydi). Helper qo’shimcha ravishda `server_pid` bo’yicha server SYSTEM nomidan ishlayotganini va uning fayl yo’li o’zi turgan papkadagi `linor-agent.exe` ekanini tekshiradi. Tekshiruv o’tmasa ulanish yopiladi, hech bir xabar o’qilmaydi va 1 soniyadan keyin qayta uriniladi. Agent UI’ni ishga tushirishda muhit blokidan `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS`, `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` va `WEBVIEW2_USER_DATA_FOLDER` o’zgaruvchilarini olib tashlaydi. Agent ishga tushganda oldingi agentdan qolgan helper va UI jarayonlarini (faol sessiyadagi, fayl yo’li `DATA_DIR\bin\` ichida bo’lgan `linor-helper.exe` va `linor-student-ui.exe`) yopadi, keyin yangilarini ishga tushiradi.
7. Helper pipe’ga ulanadi (har 1 soniyada qayta urinadi), `ready` yuboradi va xabarlarni bajaradi. Pipe uzilsa 30 soniya qayta ulanishga urinadi; ulana olmasa qulfni ochadi va tugaydi.
8. Qulflash `docs/spikes/lock.md`da tasdiqlangan usulda bajariladi: `LinorLock` desktopi, to’liq ekranli oyna, 250 ms li qayta tiklash sikli. Oynada uch qator: sarlavha (`lock.title` kaliti matni, agent tayyorlab beradi), o’qituvchi matni, pastda kichik harflar bilan `pc_name`. `lock_desktop_ok` `no` bo’lsa, Stage 0.9 jadvalidagi zaxira yo’l qo’llanadi.
9. `linor-win::kf`: `list()` va `set(id, enabled)` PowerShell orqali, `docs/spikes/kf-ids.json`dagi `Id`lar bilan. `consts.rs`da ikki ro’yxat: `KF_STATIC` = `Ctrl+Alt+Del` (sinovda aniqlangan `Id` bilan) va `Win+L`; `KF_FOCUS` = `Alt+Tab`, `Alt+F4`, `Ctrl+Esc`, `Win+Tab`, `Win+D`, `Win+R`, `Win+E`, `Win+M`, `Windows`, `Shift+Ctrl+Esc`, `Alt+Space`.
10. `lock.set`: agent `locked` va `lock_text`ni xotirada saqlaydi, helper’ga `lock` yuboradi va darhol javob qaytaradi. Shundan keyin fonda `KF_FOCUS` kalitlari yoqiladi; qulf ochilganda o’chiriladi. Helper keyinroq ulansa, `ready` kelganda joriy qulf holati unga qayta yuboriladi. `lock` yoki `unlock` logga yoziladi.
11. `msg.show`: UI’ga `msg` yuboriladi. UI ulanmagan bo’lsa `not_found`.
12. `power`: `shutdown` uchun `shutdown.exe /s /t <delay_s>`, `restart` uchun `shutdown.exe /r /t <delay_s>`, `logoff` uchun `linor-win::session::logoff`. `delay_s` 0 dan katta bo’lsa, UI’ga `power.notice` kalitidagi matn bilan `msg` yuboriladi. `power` logga yoziladi.
13. `ensure_state()` funksiyasi agent ishga tushganda va har `ENSURE_STATE_INTERVAL_MS`da bajariladi. Phase 1 dagi qadamlari: `DisableLockWorkstation` = 1; `KF_STATIC` kalitlari yoqiq; `Linor LAN` (kiruvchi UDP 47801) va `Linor Discovery` (kiruvchi UDP 47802) firewall qoidalari mavjud. Ikkala qoidaning masofaviy manzillari: `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `169.254.0.0/16`, `100.64.0.0/10`, `fc00::/7`, `fe80::/10` hamda `HKLM\SOFTWARE\Linor\Student` kalitining `LanRanges` qiymatida (REG\_MULTI\_SZ) sanab o’tilgan qo’shimcha tarmoqlar (ichki tarmog’i boshqa manzillarni ishlatadigan tashkilotlar uchun; 1.7). Agent ishga tushganda `KF_FOCUS` kalitlari bir marta o’chiriladi.
14. Helper xavfsizlik qoidalari. Helper foydalanuvchi sessiyasidagi yagona SYSTEM jarayoni, shuning uchun imkon qadar tor bo’ladi. U `Default` desktopida hech qanday oyna, dialog yoki tray belgisi yaratmaydi; yagona oynasi `LinorLock` desktopida turadi. Oyna protsedurasi faqat chizish xabarlarini qayta ishlaydi, qolganini `DefWindowProcW`ga beradi; oynada tugma va matn kiritish maydoni yo’q (bu `lock_desktop_ok` = `no` zaxira yo’lida ham majburiy). Helper buyruqni faqat `linor-helper` pipe’idan oladi; fayl ochmaydi, boshqa dastur ishga tushirmaydi, tarmoqqa chiqmaydi. Ishga tushganda `SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32)` chaqiradi; joriy papkasi `C:\Windows\System32`; muhit bloki agentdan meros olinadi, foydalanuvchinikidan emas. Foydalanuvchi boshqara oladigan har satr (oyna sarlavhasi, dastur nomi) faqat ma’lumot sifatida uzatiladi va 260 belgigacha kesiladi. Shu qoidalar `apps/student/helper/src/main.rs` boshida izoh bo’lib yoziladi.
15. Testlar: nazoratchining qarori sof funksiya qilib ajratiladi (kirish: sessiya holati va jarayonlar holati; chiqish: harakatlar ro’yxati) va test qilinadi.

**Tekshiruv** (`LINOR-S1`, `Student` kirgan).

- `dev call ... --op lesson.claim`, keyin `--op lock.set --args {"on":true,"text":"Sinov"}`: ekran 1 soniya ichida qulflanadi.
- Qulf paytida Stage 0.4 dagi kombinatsiyalar ish stolini ko’rsatmaydi.
- `lock.set` `on` = `false` bilan: ekran ochiladi, oynalar joyida turadi.
- Dars yangilanmasa, `LESSON_TTL_MS`dan keyin ekran o’zi ochiladi.
- Qulf paytida helper jarayoni o’chirilsa, 3 soniya ichida yangi helper ishga tushadi va ekran yana qulflanadi.
- `power` `restart` bilan VM qayta yuklanadi.

### Stage 1.6 — O'quvchi UI

**Maqsad:** o'quvchi sessiyasida tray belgisi va xabar oynasi; kuzatuv yashirin emasligini ko'rsatadigan yagona joy.

1. `apps/student/ui` Tauri 2 loyihasi yaratiladi (React, TypeScript, Vite, Tailwind CSS). Identifier va fayl nomi B.2 dan. Boshlang'ich oyna yo'q. `tauri-plugin-single-instance` ulanadi. `src-tauri` cargo workspace'ga, loyiha `linor-student-ui` nomi bilan pnpm workspace'ga qo'shiladi.
2. `packages/ui-kit` yaratiladi (nomi `@linor/ui-kit`): `i18n.ts` (F.6 ning 4-bandi; til `setLang(lang)` bilan almashtiriladi), Tailwind sozlamasi, komponentlar `Button`, `Card`, `Modal`, `TextField`, `Toast`.
3. Backend `\\.\pipe\linor-ui`ga ulanadi (har 1 soniyada qayta urinadi, to'xtamaydi) va `ready` yuboradi. Agent javoban `config` va joriy `tray` holatini yuboradi.
4. Tray belgisi rasmlari fayldan olinmaydi, backend'da chiziladi: 32x32 RGBA buferda to'ldirilgan doira. Ranglar: `normal` `#5B6B7A`, `lesson` `#2E9E5B`, `viewing` `#E07B00`. Tooltip: `tray.normal`, `tray.lesson` yoki `tray.viewing` kaliti matni va `pc_name`.
5. Tray menyusida bitta band bor: `tray.about`. U 420x300 o'lchamli oyna ochadi: dastur nomi, versiya, `pc_name` va `about.privacy` matni (kuzatuv haqida ochiq ogohlantirish). Dasturdan chiqish bandi yo'q.
6. `msg` kelganda `msg` nomli oyna ochiladi: 420x220, markazda, doim ustda, vazifalar panelida ko'rinmaydi, o'lchami o'zgarmaydi. Ichida matn va `common.ok` tugmasi. `duration_s` 0 dan katta bo'lsa, shu vaqtdan keyin o'zi yopiladi. Yangi xabar kelsa, ochiq oynaning matni almashtiriladi. Yopilgan oyna yo'q qilinadi.
7. `tray` kelganda belgi va tooltip almashtiriladi. Agent tomoni: dars faol bo'lsa `lesson`, aks holda `normal`; `viewing` Phase 4 da ishlatiladi.
8. Frontend'da backend bilan aloqa faqat `src/api.ts` orqali; komponentlar ichida `invoke` to'g'ridan-to'g'ri chaqirilmaydi.
9. UI holatini tiklash. UI har safar `ready` yuborganda (birinchi ishga tushishda ham, o’quvchi UI jarayonini o’chirib, nazoratchi uni qayta ishga tushirganda ham) agent `resend_ui_state()` funksiyasini chaqiradi va joriy holatni to’liq qayta yuboradi. Phase 1 da: `config` va `tray`. Keyingi Phase’lar shu funksiyaga o’z qatorini qo’shadi: Phase 4 da faol namoyish (`demo.start` va agent saqlab turgan holatdan to’liq kadr, 4.5); Phase 6 da faol ovoz (`audio.start`); Phase 7 da `login.state`, kerak bo’lsa `login.show` (7.3) va faol so’rovnoma (`poll.show`, qolgan vaqt bilan; javob berilgan bo’lsa yuborilmaydi).
10. Kompyuter kodi. `config` xabariga uch maydon qo’shiladi: `pc_code` (ochiq kalitning birinchi 8 ta hex belgisi, `XXXX-XXXX` ko’rinishida), `pc_code_long` (ochiq kalitning birinchi 20 ta hex belgisi, `XXXX-XXXX-XXXX-XXXX-XXXX` ko’rinishida; uning boshi `pc_code` bilan bir xil) va `state` (agent holati). Hex harflari katta yoziladi. Ikkala kod `tray.about` oynasida ko’rsatiladi. `state` `pending` bo’lsa, UI ekranning o’ng pastki burchagida doim ustda turadigan kichik oyna ko’rsatadi: `pending.title` matni, katta shriftda kompyuter kodi va uning ostida kichik shriftda to’liq kod (`pending.code_long` yorlig’i bilan). To’liq kod faqat qisqa kodi bir xil chiqqan ikki qurilmani ajratish uchun kerak (1.9 ning 14-pointi). Admin tasdiqlaganda agent `config`ni qayta yuboradi va oyna yopiladi.
11. Testlar: `vitest` bilan xabar oynasi komponenti (matn ko'rinadi, tugma yopadi, vaqt tugaganda yopiladi).

**Frontend paketlari qoidasi (hamma Phase uchun).** Har pnpm paketida to’rtta skript bo’ladi: `build`, `lint` (`eslint .`), `typecheck` (`tsc --noEmit`), `test` (`vitest run`). ESLint va `typescript-eslint` (tavsiya etilgan qoidalar to’plami bilan) ishlab chiqish vositasi sifatida B.7 ga qo’shimcha ravishda ruxsat etiladi; sozlamasi ildizdagi bitta `eslint.config.js` faylida turadi.

**Tekshiruv.**

- `Student` sessiyasida tray belgisi ko'rinadi; dars egallanganda yashil bo'ladi.
- `dev call ... --op msg.show --args {"text":"Salom","duration_s":0}`: xabar 1 soniya ichida chiqadi.
- Oynasiz holatda UI jarayonlari xotirasi `docs/spikes/tauri.md`dagi qiymatdan 10 MB dan ko'p farq qilmaydi.

### Stage 1.7 — O'rnatuvchi

**Maqsad:** bitta fayl o'quvchi kompyuterini tekshiradi, o'rnatadi va xonaga bog'laydi.

1. Crate `apps/student/setup` (`linor-student-setup`), konsol dasturi. Ishga tushganda yuksaltirilgan huquq tekshiriladi; yo'q bo'lsa `setup.need_admin` matni chiqadi va dastur 2 kod bilan tugaydi.
2. Yuk: `payload.zip` ichida `linor-launcher.exe`, `linor-agent.exe`, `linor-helper.exe`, `linor-student-ui.exe` va `version.txt`. `build.rs` `LINOR_PAYLOAD` muhit o'zgaruvchisidagi faylni `include_bytes!` uchun tayyorlaydi. O'zgaruvchi yo'q bo'lsa dastur bo'sh yuk bilan kompilyatsiya qilinadi va `install` 5 kod bilan tugaydi.
3. Buyruqlar: `install [--room <fayl>] [--lan-range <cidr>]... [--quiet] [--no-reboot] [--force]`, `uninstall [--keep-data]`, `status`, `import-room <fayl>`, `set-lan-ranges <cidr>...`. `--lan-range` bir necha marta berilishi mumkin; qiymatlar `LanRanges` registry qiymatiga yoziladi (1.5 ning 13-pointi). `set-lan-ranges` shu qiymatni almashtiradi va service’ni qayta ishga tushiradi; argumentsiz chaqirilsa ro’yxat bo’shatiladi. Parametrsiz ishga tushsa `install` bajariladi: o'zi turgan papkada aynan bitta `.lnrroom` fayl bo'lsa uni ishlatadi, oxirida Enter bosilishini kutadi.
4. Dastlabki tekshiruvlar, shu tartibda (qavsda chiqish kodi): yuksaltirilgan huquq (2); Windows 11 x64, build 22000 yoki undan yuqori (3); `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion` ichidagi `EditionID` qiymati quyidagilardan biri: `Enterprise`, `EnterpriseN`, `EnterpriseS`, `EnterpriseSN`, `Education`, `EducationN`, `IoTEnterprise`, `IoTEnterpriseS`, `IoTEnterpriseSK` (3); `C:\ProgramData\Linor` va `DATA_DIR` papkalaridan mavjud bo’lgani oddiy papka (reparse point emas) va egasi SYSTEM (`S-1-5-18`) yoki Administrators (`S-1-5-32-544`) bo’lishi shart (8, matn `setup.dir_foreign`: papkani oddiy foydalanuvchi oldindan yaratgan bo’lishi mumkin; administrator uni o’chirib, o’rnatishni qayta boshlaydi); o'rnatilgan versiya yukdagidan yangi emas (10; `--force` bilan o'tkazib yuboriladi). Papka egasi `linor-win::fs::dir_owner_is_admin(path)` bilan tekshiriladi (`GetNamedSecurityInfoW`, `OWNER_SECURITY_INFORMATION`, `IsWellKnownSid`).
5. O'rnatish qadamlari, shu tartibda:
   - `LinorAgent` service'i bor bo'lsa to'xtatiladi (15 soniyagacha kutiladi).
   - `INSTALL_DIR` yaratiladi; unga `linor-launcher.exe` va o'rnatuvchining o'z nusxasi yoziladi.
   - `ensure_data_dirs()` bajariladi; qolgan uch fayl `DATA_DIR\bin\<versiya>\`ga ochiladi; eski `current.txt` bor bo'lsa uning qiymati `previous.txt`ga yoziladi; `current.txt` yangilanadi.
   - B.3 dagi registry qiymatlari yoziladi.
   - Xona fayli berilgan bo'lsa, hujjat tekshiriladi: `kind` `room`, `signer` `payload.org_pk`ga teng, imzo to'g'ri. Mavjud `room.json` boshqa tashkilotniki bo'lsa, o'rnatish 4 kod bilan to'xtaydi. Tashkilot o'sha, xona boshqa bo'lsa: `room.json` almashtiriladi, `membership.json` o'chiriladi.
   - Windows xususiyatlari `Client-KeyboardFilter` va `Client-UnifiedWriteFilter`: `dism /English /online /Get-FeatureInfo /FeatureName:<nom>` chiqishida `State : Enabled` bo'lmasa, `dism /English /online /Enable-Feature /FeatureName:<nom> /NoRestart` bajariladi. Chiqish kodi 3010 muvaffaqiyatni va qayta yuklash kerakligini bildiradi.
   - `linor-launcher.exe install-service` bajariladi.
   - 1.5 ning 13-pointidagi firewall qoidalari yaratiladi.
   - `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Linor Student` kaliti yoziladi: `DisplayName`, `DisplayVersion`, `Publisher` (`Linor`), `UninstallString`.
   - Service ishga tushiriladi; `identity.key` paydo bo'lishi 10 soniyagacha kutiladi.
   - Xulosa chop etiladi: versiya, agent holati, kompyuter kodi (ochiq kalitning birinchi 8 ta hex belgisi, `XXXX-XXXX` ko'rinishida), qayta yuklash kerakligi. `--no-reboot` ham, `--quiet` ham berilmagan bo'lsa, qayta yuklashga rozilik so'raladi.
6. `uninstall`: dastur `INSTALL_DIR` ichidan ishga tushirilgan bo'lsa, avval o’zini `%TEMP%\linor-uninstall-<tasodifiy>.exe` nomi bilan nusxalaydi, shu nusxani o’sha argumentlar va `--from-temp` bayrog’i bilan ishga tushiradi va o’zi tugaydi (ishlayotgan fayl o’zini o’chira olmaydi). Nusxa quyidagilarni bajaradi: service to'xtatiladi va o'chiriladi; firewall qoidalari, `DisableLockWorkstation`, `Uninstall` kaliti va `HKLM\SOFTWARE\Linor\Student` o'chiriladi; `KF_STATIC` va `KF_FOCUS` kalitlari o'chiriladi; `INSTALL_DIR` o'chiriladi; `--keep-data` berilmagan bo'lsa `DATA_DIR` ham. Oxirida nusxa o’z faylini `MoveFileExW` (`MOVEFILE_DELAY_UNTIL_REBOOT`) bilan keyingi yuklashda o’chiriladigan qilib belgilaydi. Windows xususiyatlari o'chirilmaydi.
7. `status`: o'rnatilgan versiya, service holati, agent holati, kompyuter kodi, ikkala xususiyatning holati.
8. `import-room`: 5-pointdagi xona qadami, keyin service qayta ishga tushiriladi.
9. Chiqish kodlari: 0 muvaffaqiyat; 2 huquq yo'q; 3 Windows mos emas; 4 xona ziddiyati; 5 yuk yo'q; 8 begona papka; 10 boshqa xato. Har xato matni `setup.*` kalitlaridan olinadi.
10. `cargo xtask package-student`: to'rtta binarni `--release` bilan yig'adi (UI uchun avval `pnpm --filter linor-student-ui build`), `dist/student/payload.zip`ni yasaydi, `LINOR_PAYLOAD`ni o'rnatib o'rnatuvchini yig'adi va `dist/student/linor-student-setup.exe`ga ko'chiradi.
11. `cargo xtask set-version <x.y.z>`: ildiz `Cargo.toml`, ikkala `tauri.conf.json` va (mavjud bo'lsa) `extension/manifest.json`dagi versiyani almashtiradi, keyin `cargo check` bajaradi.
12. Testlar: nashrni tekshiradigan sof funksiya (ro'yxatdagi har qiymat qabul qilinadi; `Professional` va `Core` rad etiladi); xona hujjatini tekshirish; DISM chiqishini o'qiydigan funksiya.

**Tekshiruv** (`clean` snapshot).

- O'rnatuvchi `.lnrroom` bilan ishga tushiriladi; qayta yuklashdan keyin `status` `pending` ko'rsatadi.
- O'rnatuvchi ikkinchi marta ishga tushirilsa, xatosiz tugaydi va `room.json` saqlanib qoladi.
- `uninstall`dan keyin service, papkalar, firewall qoidalari va registry kalitlari yo'q.
- Oddiy (yuksaltirilmagan) ishga tushirishda chiqish kodi 2.

### Stage 1.8 — O'qituvchi ilovasi: tashkilot, xona, kalitlar

**Maqsad:** admin tashkilot kalitini yaratadi, zaxiralaydi va xona paketini chiqaradi.

1. `apps/teacher` Tauri 2 loyihasi (React, TypeScript, Vite, Tailwind CSS, `@linor/ui-kit`, `@linor/proto`). Identifier va nom B.2 dan. Oyna 1280x800, eng kichigi 1024x700. `tauri-plugin-single-instance` va `tauri-plugin-dialog` ulanadi. Loyiha workspace'larga qo'shiladi; pnpm paket nomi `linor-teacher`.
2. Backend modullari: `db` (F.9, migratsiya), `keys` (D.7), `org`, `rooms`, `commands`, `events`. Ishga tushganda `TEACHER_DIR` yaratiladi, baza ochiladi, `teacher_key.bin` o'qiladi yoki yaratiladi.
3. `meta.org_pk` yo'q bo'lsa, birinchi ishga tushirish ustasi ochiladi. Birinchi ekranda ikki tanlov: yangi tashkilot yaratish; zaxiradan tiklash.
4. Yangi tashkilot: maydonlar tashkilot nomi (1–80 belgi), ism (1–60), Boshqaruv paroli ikki marta (kamida 8 belgi). `org_create` buyrug'i tashkilot kalitini yaratadi va D.7 bo'yicha `org_key.json`ga yozadi; o'z ruxsatnomasini imzolaydi (`roles` ikkalasi, `rooms` `["*"]`, `not_before_ms` = hozir − 86400000, `not_after_ms` = hozir + 315360000000); `permits` (`mine` = 1) va `meta`ni to'ldiradi.
5. Zaxira ekrani: `.lnrkey` faylini saqlash majburiy; fayl saqlanmaguncha "Keyingi" tugmasi o'chiq turadi. Ekranda kalit yo'qolsa barcha kompyuterlarni qayta ulash kerak bo'lishi yozilgan. Zaxira fayli D.7 ning 4-bandidagi maydonlarga qo'shimcha ikki maydon oladi: `rooms` (xona hujjatlari) va `agents` (`agent_pk`, `room_id`, `pc_name`, `membership_doc`).
6. Birinchi xona ekrani: nom (1–40 belgi). `room_create`: `room_id` yangi UUID, `relay_url` `null`, hujjat tashkilot kaliti bilan imzolanadi.
7. Xona paketi ekrani: `.lnrroom` faylini saqlash (taklif etiladigan nom `<xona nomi>.lnrroom`) va o'quvchi kompyuterlariga o'rnatish bo'yicha qisqa yo'riqnoma (`wizard.install_help` kaliti).
8. Zaxiradan tiklash: `.lnrkey` tanlanadi, parol so'raladi, kalit ochilishi tekshiriladi. Keyin `org_key.json` va `meta` yoziladi, ism so'raladi, shu ilovaning kaliti uchun yangi ruxsatnoma imzolanadi, zaxiradagi `rooms` va `agents` bazaga yoziladi.
9. Boshqaruv qulfi: `admin_unlock(password)` tashkilot seed'ini xotiraga ochadi (D.1 ning 3-bandi va D.7 ning 3-bandi). `admin_lock()` seed baytlarini nol bilan to'ldiradi. Har ochilish `audit`ga `admin_unlock` bo'lib yoziladi.
10. Asosiy oyna: chapda xonalar ro'yxati, uning pastida "Boshqaruv" tugmasi va sozlamalar (til, ism); o'ngda tanlangan sahifa. Boshqaruv parol oynasidan keyin ochiladi. Phase 1 dagi varaqlari: "Xonalar", "Kompyuterlar" (1.9), "Zaxira".
11. "Xonalar" varag'i: yaratish; nomini o'zgartirish (hujjat o'sha `room_id` bilan qayta imzolanadi); paketni eksport qilish; o'chirish (faqat `active` kompyuteri yo'q xona).
12. "Zaxira" varag'i: zaxira faylini qayta saqlash. Xona yoki kompyuter ro'yxati oxirgi zaxiradan keyin o'zgargan bo'lsa (`meta.backup_ms` va `meta.changed_ms` solishtiriladi), asosiy oynada `backup.stale` ogohlantirishi turadi.
13. Buyruqlar ro'yxati (aynan shu nomlar): `app_status`, `org_create`, `org_restore`, `backup_export`, `admin_unlock`, `admin_lock`, `room_list`, `room_create`, `room_rename`, `room_delete`, `room_export`, `settings_get`, `settings_set`. Har buyruq xatoda `{ code, params }` qaytaradi; frontend `error.<code>` matnini ko'rsatadi.
14. Frontend: `src/api.ts` (har buyruqqa bitta tipli funksiya), `src/store.ts` (`zustand`: `status`, `rooms`, `adminUnlocked`, `snapshot`), sahifalar `src/pages/`da, komponentlar `src/components/`da.
15. `cargo xtask package-teacher`: `pnpm install`, `pnpm --filter linor-teacher build`, keyin `apps/teacher`da `cargo tauri build`; o'rnatuvchi `dist/teacher/`ga ko'chiriladi.
16. Testlar: kalitni shifrlash va ochish; noto'g'ri parol; 5 xatodan keyin kutish; `org_create` yaratgan ruxsatnoma `verify_permit`dan o'tadi; zaxira va tiklash aylanishi; migratsiya bo'sh bazada. Frontend: usta formalarining tekshiruvi.

**Tekshiruv.**

- Yangi tashkilot yaratiladi, zaxira va xona paketi saqlanadi.
- Ilova qayta ochilganda usta chiqmaydi, xona ro'yxatda turadi.
- `TEACHER_DIR` o'chirilib zaxiradan tiklansa, tashkilot nomi va xona qaytadi.
- Noto'g'ri Boshqaruv paroli bilan varaqlar ochilmaydi.

### Stage 1.9 — O'qituvchi ilovasi: xona ko'rinishi va dars

**Maqsad:** o'qituvchi xonani ko'radi, darsni boshlaydi va kompyuterlarni boshqaradi.

1. `net` moduli: ilova ochilganda o'qituvchi `ep_lan`i quriladi (E.1). `linor-win::net::ipv4_interfaces()` har faol interfeysning manzili va yo'naltirilgan broadcast manzilini beradi (`GetAdaptersAddresses`).
2. Topish sikli E.2 ning 1-bandi bo'yicha ishlaydi. Javobni qayta ishlash: `room_id` bizning xonalarimizdan bo'lmasa tashlab yuboriladi; `agent_pk` bazada yo'q bo'lsa, `pending` holati bilan qator qo'shiladi (`active` uchun isbot kerak, E.2 ning 7-bandi); `last_ip`, `last_seen_ms`, `agent_ver` yangilanadi; `pending` qatorda `pc_name` ham yangilanadi.
3. Kompyuter onlayn hisoblanadi, agar oxirgi javobidan beri `AGENT_OFFLINE_AFTER_MS` o'tmagan bo'lsa.
4. Ulanish menejeri faqat tanlangan xona bilan ishlaydi. Har onlayn `active` kompyuter uchun: `linor/session/1` ulanishi, `hello` (o'z ruxsatnomasi bilan), keyin har `STATUS_POLL_MS`da `status.get`. Xatoda ulanish yopiladi va kompyuter onlayn bo'lsa 3 soniyadan keyin qayta uriniladi. Boshqa xona tanlansa, hamma ulanish yopiladi. Dars faol paytda boshqa xonaga o'tish taqiqlanadi (`lesson_active` xatosi).
5. Holat surati: `RoomSnapshot { room_id, lesson, pcs }`. `lesson`: `{ lesson_id, mine, owner_name, started_ms }` yoki `null`. Har `pcs` elementi: `agent_pk`, `pc_name`, `state`, `online`, `connected`, `user`, `locked`, `agent_ver`, `busy_owner`, `error`. Surat o'zgarganda `room_state` hodisasi bilan frontend'ga yuboriladi, sekundiga ko'pi bilan 4 marta. Frontend suratni butunlay almashtiradi.
6. `lesson_start(room_id)`: yangi `lesson_id` yaratiladi; har ulangan kompyuterga `lesson.claim` yuboriladi (`force` `false`). Birortasi boshqa egali `busy` qaytarsa, egallanganlari `lesson.release` qilinadi va `busy` xatosi egasining ismi bilan qaytariladi. Ulangan kompyuter yo'q bo'lsa `no_agents` xatosi. Muvaffaqiyatda `lessons` jadvaliga qator yoziladi.
7. Dars davomida har kompyuterga har `LESSON_RENEW_MS`da `lesson.renew` yuboriladi. `not_found` kelsa: qayta `lesson.claim`, keyin kerakli holat qayta qo'llanadi. Dars davomida ulangan yangi kompyuter avtomatik egallanadi; u `busy` qaytarsa, `busy_owner` maydoni to'ldiriladi va u o'tkazib yuboriladi.
8. Kerakli holat: `DesiredState { locked, lock_text }` dars bilan birga yashaydi. `resync(agent)` uni bitta kompyuterga qo'llaydi: `locked` `true` bo'lsa `lock.set` yuboradi. Keyingi Phase'lar shu strukturaga maydon qo'shadi.
9. `lesson_end()`: hamma kompyuterga `lesson.release`, `lessons.ended_ms` to'ldiriladi, kerakli holat tozalanadi. Dars faol paytda ilova yopilmoqchi bo'lsa tasdiq so'raladi; tasdiqlansa avval `lesson_end` bajariladi.
10. Harakat buyruqlari: `lock_set(targets, on, text)`, `msg_send(targets, text, duration_s)`, `power_send(targets, action, delay_s)`. `targets` `"all"` yoki `agent_pk` ro'yxati. So'rovlar parallel yuboriladi; natija har kompyuter uchun alohida qaytadi (`ok` yoki xato kodi). `lock_set` `"all"` bilan chaqirilsa, kerakli holat ham yangilanadi. Dars faol bo'lmasa uchala buyruq `no_lesson` xatosini qaytaradi.
11. Xona sahifasi: sarlavhada xona nomi, onlayn soni (`n/m`), dars tugmasi (boshlash yoki tugatish, o'tgan vaqt bilan). Xona boshqa o'qituvchida band bo'lsa, sarlavha ostida `room.busy` matni egasining ismi bilan turadi va dars tugmasi o'chiq. Asboblar: hammasini qulflash, hammasini ochish, xabar, quvvat (o'chirish, qayta yuklash, tizimdan chiqish; har biri tasdiq oynasi bilan).
12. Kompyuter kartochkalari to'r ko'rinishida, `pc_name` bo'yicha tabiiy tartibda (`PC-2` `PC-10`dan oldin). Kartochkada nom, holat belgisi (oflayn, onlayn, qulflangan, band, xato) va foydalanuvchi nomi. Bosish tanlaydi, `Ctrl` bilan bosish tanlovga qo'shadi. Tanlov bo'lsa, asboblar faqat tanlanganlarga qo'llanadi. O'ng tugma menyusi: qulflash yoki ochish, xabar, quvvat.
13. Qulflash oynasi: ixtiyoriy matn (200 belgigacha), standart qiymati `lock.default_text`.
14. Boshqaruv, "Kompyuterlar" varag'i, xonalar bo'yicha guruhlangan. Har `pending` qatorda: Windows nomi, IP manzil, kompyuter kodi (`XXXX-XXXX`), birinchi ko’ringan vaqt, nom maydoni va "Tasdiqlash" tugmasi. Kodni ilova `agent_pk`dan o’zi hisoblaydi (1.6 dagi qoida bilan). Kompyuter kodi o’sha kompyuter ekranidagi `pending` oynasidagi kod bilan bir xil bo’lishi kerak (1.6); varaqda shu haqda eslatma turadi. Kod 32 bitli, shuning uchun u tasodifan yoki ataylab bir xil chiqishi mumkin: bazadagi `pending` yoki `active` holatli ikki yoki undan ko’p qatorda kod bir xil bo’lsa, o’sha qatorlar qizil bilan ajratiladi va `pcs.code_duplicate` ogohlantirishi chiqadi. Bunday `pending` qatorda "Tasdiqlash" o’chirilmaydi (aks holda begona qurilma haqiqiy kompyuterni tasdiqlatmay qo’ya olardi), lekin u avval `pcs.code_duplicate_confirm` oynasini ochadi. Oyna adminga shu kompyuterning o’zi oldiga borishni va ekranidagi `pending` oynasida turgan to’liq kodni (`pc_code_long`, 80 bit; uni ataylab moslab bo’lmaydi) o’qishni aytadi hamda to’liq kodning oxirgi 8 belgisini (oxirgi ikki guruh) kiritishni so’raydi; chiziqchasiz yoki kichik harf bilan yozilgani ham qabul qilinadi. Kiritilgan belgilar shu qatorning `agent_pk`sidan hisoblangan to’liq kodning oxirgi 8 belgisiga teng bo’lsa, tasdiqlash odatdagidek davom etadi; teng bo’lmasa `pcs.code_mismatch` xatosi chiqadi (bu qator boshqa qurilmaniki) va hech narsa o’zgarmaydi. Haqiqiy kompyuter tasdiqlangach, begona qator “Rad etish” bilan olib tashlanadi. Tasdiqlash: `linor/admin/1` ulanishi, `hello`, a'zolik hujjati tashkilot kaliti bilan imzolanadi, `membership.put`; muvaffaqiyatda qator `active` bo'ladi va `audit`ga `agent_approve` yoziladi. "Hammasini tasdiqlash": avval tasdiq oynasi ochiladi; unda kompyuterlar soni va har birining kodi, Windows nomi va IP manzili turadi (kodi takrorlangan qatorlar bu ro’yxatga kirmaydi, ular faqat bittalab tasdiqlanadi). Admin sonni xonadagi haqiqiy kompyuterlar soni bilan solishtiradi va begona qatorni ro’yxatdan chiqarib tashlay oladi. Tasdiqdan keyin kompyuterlar `last_ip` bo'yicha tartiblanadi va `<prefiks>-01`, `<prefiks>-02` va hokazo deb nomlanadi; prefiksni admin kiritadi. “Rad etish” tugmasi qatorni o’chirmaydi, uning holatini `ignored` qiladi (qator o’chirilsa, qurilma keyingi probe’da yana `pending` bo’lib qaytardi). `ignored` qator ro’yxatda ko’rinmaydi va topish sikli uning holatini o’zgartirmaydi. Varaq pastidagi “E’tiborsiz qoldirilganlar” ro’yxatida bunday qatorlar turadi; undagi “Qaytarish” tugmasi holatni yana `pending` qiladi.
15. `active` qatorlarda: nomini o'zgartirish (`agent.rename`, keyin bazada yangilanadi); ro'yxatdan olib tashlash (bazada `removed` qilinadi, `audit`ga `agent_remove` yoziladi; agentdagi a'zolik Phase 8 gacha o'zgarmasligi haqida ogohlantirish chiqadi).
16. Soat nazorati: `hello` javobidagi `time_ms` o’qituvchi kompyuteri vaqtidan 10 daqiqadan ko’p farq qilsa, `pcs` elementiga qo’shiladigan `clock_bad` maydoni `true` bo’ladi va kartochkada `pc.clock_bad` ogohlantirishi ko’rinadi. Bunday kompyuterda D.4 ning 8-qadami ishlashi mumkin, shuning uchun admin uning soatini yoki BIOS batareyasini tuzatadi.
17. Manzil bo’yicha qidirish. “Kompyuterlar” varag’ida har xona uchun “Manzillar” maydoni bor: bitta IP (`10.1.5.20`), oraliq (`10.1.5.20-10.1.5.60`) yoki tarmoq (`10.1.5.0/24`) kiritiladi; jami 1024 manzildan oshsa rad etiladi. Ro’yxat `meta.scan_ranges_<room_id>` kalitida saqlanadi. Bu manzillar har siklda emas, E.2 ning 1-bandidagi tartibda supuriladi (tanlangan xona har 60 soniyada, qolganlari har 300 soniyada); varaqdagi “Qidirish” tugmasi tanlangan xonani darhol supuradi. Bu o’qituvchi kompyuteri boshqa subnet yoki VLAN’da turgan va broadcast yetib bormaydigan tarmoqlar uchun. Wi-Fi’da mijozlar bir-biridan ajratilgan bo’lsa (client isolation), LAN yo’li umuman ishlamaydi; bu holat `docs/manual/troubleshooting.md`da tushuntiriladi (8.9).
18. Testlar: dars menejeri soxta agent bilan (egallash, `busy`da qaytarish, `not_found`dan keyin qayta egallash va `resync`, kech ulangan kompyuter); tabiiy tartiblash; kod funksiyalari (`pc_code`, `pc_code_long`; to’liq kodning boshi qisqa kodga teng); takrorni aniqlash va to’liq kodning oxirgi 8 belgisini tekshirish (qisqa kodi bir xil ikki kalit bilan: o’z kalitining belgilari o’tadi, sherigining belgilari o’tmaydi; chiziqchasiz va kichik harfli yozuv qabul qilinadi); frontend'da kartochkaning besh holati va `pcs.code_duplicate_confirm` oynasi. Sinov uchun `cargo xtask dev code-twins` qo’shiladi: tasodifiy seed’lar yaratib, ochiq kalitining birinchi 8 ta hex belgisi bir xil bo’lgan ikkita seed topadi (odatda 100 mingga yaqin urinish yetadi) va ikkalasini D.1 dagi ko’rinishda (64 ta hex belgi) chop etadi. Birlik testlari uchun shunday bir juft oldindan topilib, test faylida konstanta sifatida saqlanadi.

**Tekshiruv** (ikkala VM'da agent o'rnatilgan).

- Ikkala kompyuter "Kompyuterlar" varag'ida `pending` bo'lib ko'rinadi; tasdiqlangach xona sahifasida onlayn.
- Dars boshlanadi; "Hammasini qulflash" ikkala ekranni 1 soniya ichida qulflaydi.
- Bitta VM qulf paytida qayta yuklansa, ish stoli chiqqach 15 soniya ichida yana qulflanadi.
- `cargo xtask dev call` bilan boshqa ruxsatnomadan dars egallansa, ilovada xona band ko'rinadi.
- Kod takrori sinovi (oxirida bajariladi). Ikkala VM toza snapshot’ga qaytariladi va agent o’rnatiladi. Tasdiqlashdan oldin har birida `LinorAgent` service’i to’xtatiladi, `DATA_DIR\state\identity.key` fayliga `cargo xtask dev code-twins` chop etgan ikki qiymatdan biri yoziladi va service qayta ishga tushiriladi. Kutilgan natija: ikkala ekrandagi `pending` oynasida qisqa kod bir xil, to’liq kod har xil; ilovada ikkala qator qizil; “Tasdiqlash” to’liq kodning oxirgi 8 belgisini so’raydi; o’sha VM ekranidagi belgilar bilan qator tasdiqlanadi, ikkinchi VM’niki bilan `pcs.code_mismatch` chiqadi.

### Stage 1.10 — Phase 1 dars sinovi

**Maqsad:** birinchi versiyani haqiqiy sharoitda tekshirish.

1. `cargo xtask set-version 0.1.0` bajariladi, ikkala paket yig'iladi.
2. Odam toza snapshot'dan boshlab to'liq yo'lni bosib o'tadi: o'qituvchi ilovasini o'rnatish, tashkilot yaratish, xona paketi, ikkala VM'ga o'rnatish, tasdiqlash.
3. Quyidagi jadvaldagi har sinov bajariladi va natijasi `docs/TESTLOG.md`ga yoziladi.
4. Imkon bo'lsa haqiqiy sinfda (kamida 10 ta kompyuter) bitta dars o'tiladi; kuzatilgan muammolar `docs/TESTLOG.md`ga yoziladi va tuzatiladi.
5. `v0.1.0` tegi qo'yiladi, VM'larda `p1-ok` snapshot olinadi.

| Sinov | Kutilgan natija |
| --- | --- |
| Dars boshlash, qulflash, ochish | har biri 1 soniya ichida |
| 500 belgili xabar | to'liq ko'rinadi |
| O'qituvchi ilovasi Task Manager'dan o'chiriladi | `LESSON_TTL_MS` + 5 soniya ichida ekranlar ochiladi, tray belgisi kulrang |
| Tarmoq kabeli 30 soniyaga uziladi | kompyuter oflayn bo'ladi; ulangach holat o'zi tiklanadi |
| Nusxalangan `.lnrroom` bilan uchinchi kompyuter | `pending` bo'lib ko'rinadi; ekranida va ro’yxatda bir xil kod turadi; tasdiqlanmaguncha boshqarib bo'lmaydi |
| “Rad etish” bosilgan qurilma tarmoqda qoladi | 1 daqiqadan keyin ham ro’yxatga qaytmaydi; “E’tiborsiz qoldirilganlar”da turadi |
| Boshqa tashkilot kaliti bilan `dev call` | `unauthorized` |
| `Student` akkauntidan `DATA_DIR\state`ni o'qish | rad etiladi |
| `Student` nomidan `linor-helper.exe` jarayonini yopishga urinish | rad etiladi |
| `Student` qo’lda ishga tushirgan `linor-student-ui.exe` nusxasi | agent ulanishni uzadi (PID mos emas); haqiqiy UI ishlashda davom etadi |
| `Student` UI pipe’i nomida o’z server nusxasini ochishga urinadi (nom UI jarayonining buyruq satridan olinadi; PowerShell: `[System.IO.Pipes.NamedPipeServerStream]::new('<nom>','InOut',254)`) | rad etiladi; UI va agent aloqasi uzilmaydi |
| `Student` UI jarayonini Task Manager'dan o’chiradi | 3 soniya ichida UI qayta ishga tushadi va tray holati tiklanadi |
| O'qituvchi kompyuteri boshqa subnet’da (imkon bo’lsa) | manzil bo’yicha qidirish bilan kompyuterlar topiladi |
| Agentning bo'sh holatdagi sarfi | barcha o'quvchi jarayonlari jami 150 MB dan kam, protsessor 2% dan kam |
| 8 soat uzluksiz ishlash | xotira 20 MB dan ko'p o'smaydi, logda xato yo'q |

## Phase 2 — Guard asosi

Bu Phase oxirida admin LAN orqali xonaga internet qoidalarini qo’yadi, ular admin kompyuteri o’chiq bo’lsa ham o’quvchi kompyuterida ishlayveradi; o’qituvchi dars davomida qoidalarni vaqtincha qattiqlashtiradi yoki ruxsat etilgan doirada yumshatadi va kim nimaga kirganini ko’radi.

**Natija:** versiya `0.2.0`. **Kirish sharti:** Phase 1 dars sinovi o’tgan. **Yangilash usuli:** bu Phase’da o’quvchi kompyuterlari o’rnatuvchini qayta ishga tushirish bilan yangilanadi.

### Stage 2.1 — Siyosat dvigateli

**Maqsad:** F.1–F.4 ning sof (Windows’siz) amalga oshirilishi va to’liq test to’plami.

1. `linor-core`da `policy` moduli yaratiladi: `rule`, `base`, `layer`, `matcher`, `decide`, `safesearch`.
2. `rule.rs`: `Rule` enum’i ikki variantli: `Domain(String)` va `Path { domain, path }`. `normalize_rule(input) -> Result<Rule, RuleError>` F.3 dagi yetti qadam tartibida. JSON’da qoida kanonik satr bo’lib yoziladi va o’qilganda qayta tekshiriladi.
3. `base.rs`: `BasePolicy` strukturasi F.1 jadvalidagi hamma maydon va standart qiymatlar bilan; har ichki struktura `#[serde(default)]`. `validate()` F.1 dagi sakkizta tekshiruv qoidasini bajaradi va birinchi buzilgan maydon nomini qaytaradi.
4. `layer.rs`: `Layer` (F.2 jadvali), `validate()` va `StoredLayer` (F.2 dagi fayl shakli).
5. `matcher.rs`: `DomainSet` domen qoidalaridan quriladi (xesh to’plam). `best_match(host)` hostning har qo’shimchasini label chegarasi bo’yicha, eng uzunidan boshlab tekshiradi va mos kelgan qoidani aniqligi bilan qaytaradi.
6. `decide.rs`: `Engine::build(base, layer, relay_host)` to’plamlarni oldindan quradi. `decide(host) -> Decision { action, reason }` F.4 dagi to’qqiz qadamni aynan shu tartibda bajaradi. Kategoriyalar Phase 5 gacha bo’sh to’plam.
7. Odam `https://www.google.com/supported_domains` faylini yuklab, `lists/builtin/google_domains.txt`ga saqlaydi. `safesearch.rs` bu faylni `include_str!` bilan oladi (har qator boshidagi nuqta olib tashlanadi) va F.4 jadvali bo’yicha `host → maqsad host` lug’atini quradi.
8. Jadvalli testlar: `crates/linor-core/tests/decide_cases.json` faylida kamida 40 ta holat, har biri `{ name, base, layer, host, action, reason }`. F.4 ning har qadami kamida uchta holat bilan qoplanadi, jumladan: qat’iy blokni dars qatlami ocha olmaydi; yumshoq blokni `may_allow` = `soft` bo’lsa ochadi, `none` bo’lsa ochmaydi; `docs.google.com` ruxsat va `google.com` blok birga kelganda aniqroq qoida yutadi; teng aniqlikda blok yutadi; dars `allowlist` rejimi `may_allowlist` = `false` bo’lsa e’tiborga olinmaydi; `SYSTEM_ALLOW` har rejimda ochiq.
9. Normallashtirish testlari, kamida 25 ta kirish. Majburiy holatlar: `HTTPS://WWW.Example.com/` → `example.com`; `youtube.com/shorts/` → `youtube.com/shorts`; `||ads.example.com^` → `ads.example.com`; `example.com:8080/a?b=1#c` → `example.com/a`; kirill domen punycode’ga o’tadi; `a b.com`, `user@host.com`, bo’sh satr va 254 belgili domen xato beradi.
10. `BasePolicy` va `Layer` turlari TypeScript’ga eksport qilinadi (`cargo xtask gen-ts`).

**Tekshiruv.**

- `cargo test -p linor-core policy` o’tadi.
- `decide_cases.json`dagi holatlar soni 40 dan kam emas.

### Stage 2.2 — Asosiy siyosatni qabul qilish

**Maqsad:** agent faqat admin imzolagan, yangiroq siyosatni qabul qiladi va uni diskda saqlaydi.

1. `OPS` jadvaliga E.5 ning Phase 2 qatorlari qo’shiladi.
2. `policy.put` tekshiruvlari, shu tartibda: `kind` `policy_base` (`bad_request`); imzo to’g’ri (`bad_request`); `check_admin_signed` o’tadi (`forbidden`); payload o’qiladi va `validate()` o’tadi (`bad_request`, `msg`da maydon nomi); `room_id` agentnikiga teng (`bad_request`); `serial` D.8 ning 1-qoidasiga mos (`conflict` yoki `bad_request`).
3. Tekshiruvlardan keyin: hujjat `state\policy_base.json`ga atomik yoziladi; yangi `Engine` quriladi va `RwLock<Arc<Engine>>` ichida almashtiriladi; `ipconfig /flushdns` bajariladi; `policy` logga yoziladi; `ensure_state()` chaqiriladi; javob `{ serial }`.
4. `policy.get` saqlangan hujjatni yoki `null`ni qaytaradi.
5. Agent ishga tushganda `policy_base.json` qayta tekshiriladi. Bu yerda `check_admin_signed` `now_ms` o’rniga hujjatning `issued_ms` qiymati va bo’sh `revoked` ro’yxati bilan chaqiriladi. O’tmasa, 1.3 ning 11-pointi qo’llanadi.
6. `revocations.put` va `revocations.get` (D.8 ning 2-qoidasi; ikkalasi `linor/session/1`da, istalgan rol, faqat LAN). `revocations.put` tekshiruvlari shu tartibda: `kind` `revocations` (`bad_request`); `signer` `org_pk`ga teng va imzo to’g’ri (`forbidden`); `revoked` 2000 elementdan oshmaydi (`bad_request`); `serial` saqlanganidan katta (`conflict`, `stored_serial` bilan). Keyin elementlar `state\revoked.json`dagi to’plamga qo’shiladi (tartibi saqlanadi), `serial` va hujjatning o’zi yoziladi va ochiq ulanishlar darhol qayta tekshiriladi (D.6 ning 8-qoidasi); javob `{ serial }`. Fayl ko’rinishi: `{ org_pk, serial, revoked, doc }`, bunda `doc` oxirgi qabul qilingan `SignedDoc`; undagi `org_pk` agentning joriy `org_pk`siga teng bo’lmasa (kompyuter boshqa tashkilotga o’tgan), fayl bo’sh deb hisoblanadi. `revocations.get` javobi `{ serial, doc }`: `serial` saqlangan qiymat (fayl bo’sh bo’lsa 0), `doc` esa faqat `serial` so’rovdagi `have`dan (berilmasa 0) katta bo’lganda to’ldiriladi, aks holda `null`. Yuboruvchining kimligi tekshirilmaydi: hujjatni istalgan ruxsatnomali ilova uzata oladi, ishonch faqat imzoga. D.4 va D.6 dagi `revoked` shu to’plamdan olinadi (D.6 ning 3 va 8-qoidalari).
7. `hello` javobida `caps`ga `guard` qo’shiladi; `status.get`da `guard.base_serial` va `revocations_serial` haqiqiy qiymat oladi.
8. `cargo xtask dev policy --org <papka> --file <draft.json> --room <uuid> --serial <n>` qo’shiladi: siyosatni tashkilot kaliti bilan imzolab chop etadi. `cargo xtask dev revocations --org <papka> --serial <n> --revoke <serial>...` ham qo’shiladi: bekor qilish hujjatini (D.8) imzolab chop etadi.
9. Testlar: to’g’ri hujjat qabul qilinadi; teng yoki kichik serial `conflict` (`stored_serial` bilan); boshqa xona; o’qituvchi imzosi `forbidden`; buzilgan payload; qayta ishga tushgandan keyin siyosat joyida; D.8 ning 1-qoidasi yordamchi admin imzosi bilan (hujjat saqlangan va saqlanmagan holatlar, ikkala chegara, `serial_jump`); `revocations.put`: yordamchi admin imzolagan hujjat `forbidden`, elementlar to’plamga qo’shiladi, keyingi hujjatda tushirib qoldirilgan serial to’plamda qoladi, boshqa `org_pk`li fayl bo’sh hisoblanadi, faqat `teacher` roli bor ulanishdan kelgan hujjat ham qabul qilinadi; `revocations.get`: `have` saqlangan serialdan kichik bo’lsa hujjat qaytadi, teng yoki katta bo’lsa `doc` `null`, fayl bo’sh bo’lsa `serial` 0; `via` = `Net` bo’lgan ulanishda ikkala buyruq `lan_only`; bekor qilingan ruxsatnomali ochiq ulanish keyingi tekshiruvda yopiladi (test uchun tekshiruv oralig’i 200 ms).

**Tekshiruv.**

- `dev policy` yaratgan hujjat `--alpn admin --op policy.put` bilan qabul qilinadi; xuddi shu hujjat ikkinchi marta `conflict` qaytaradi.
- `--alpn session` orqali `policy.put` `unsupported` qaytaradi.
- `dev revocations` yaratgan hujjat `--alpn session --op revocations.put` bilan qabul qilinadi; `--op revocations.get` o’sha hujjatni qaytaradi; `status.get`dagi `revocations_serial` hujjat serialiga teng.

### Stage 2.3 — DNS proksi

**Maqsad:** agent ichida F.4 dagi DNS javob tartibini bajaradigan mahalliy server.

1. Agentda `dns` moduli: `server` (tinglovchilar), `handler` (F.4 tartibi), `upstream`, `stats`. `handler` upstream’ni `Resolver` trait’i orqali chaqiradi, shunda testda soxta upstream beriladi.
2. Tinglovchilar: `127.0.0.1:53` va `[::1]:53`, har birida UDP va TCP. Ular faqat `policy_base.json` mavjud bo’lganda ochiladi. Port band bo’lsa xato logga yoziladi va har 10 soniyada qayta uriniladi; tinglovchilar ochilmaguncha 2.4 dagi DNS almashtirish bajarilmaydi.
3. So’rov `hickory-proto` bilan o’qiladi. O’qilmagan paket UDP’da tashlab yuboriladi, TCP’da ulanish yopiladi. Javobda so’rovning `id` va `RD` bayrog’i saqlanadi, `QR` va `RA` o’rnatiladi.
4. Upstream’ga UDP so’rov: bir vaqtda ko’pi bilan 16 ta (semafor). Har so’rov uchun 53000–53015 oralig’idan bo’sh mahalliy portga bog’langan yangi soket ochiladi. Javob 2 soniya kutiladi; kelmasa keyingi server sinaladi; hech biri javob bermasa `SERVFAIL` qaytariladi.
5. Mijoz TCP orqali so’rasa, upstream’ga ham TCP bilan (xuddi shu port oralig’idan, chegara 3 soniya) uzatiladi. Upstream’ning UDP javobi o’zgarishsiz qaytariladi (kesilgan bayrog’i bilan birga), TTL esa F.4 ning 8-qadami bo’yicha tuzatiladi.
6. Xavfsiz qidiruv (F.4 ning 6-qadami): maqsad hostning manzillari 60 soniya xotirada saqlanadi, shunda har so’rovda ikki marta upstream’ga murojaat qilinmaydi.
7. Har so’rovda joriy `Engine` `Arc` nusxasi bilan olinadi; siyosat almashganda davom etayotgan so’rovlar eski dvigatel bilan tugaydi.
8. Hisoblagichlar xotirada: `queries_total`, `blocked_total`, `upstream_fail_total`. Soatiga bir marta logga yoziladi.
9. Testlar (soxta upstream bilan): blok javobi `A`, `AAAA` va boshqa tur uchun; `use-application-dns.net` uchun `NXDOMAIN`; `.local` va bitta label’li nom siyosatsiz o’tadi; TTL 60 ga tushiriladi; xavfsiz qidiruvda manzillar asl nom ostida qaytadi; jadvaldagi host uchun 65-tur javobsiz `NOERROR`.
10. Integratsiya testi: server test uchun `127.0.0.1`ning tasodifiy portida ochiladi; `hickory-proto` bilan yasalgan haqiqiy so’rovlar UDP va TCP orqali yuboriladi.

**Tekshiruv** (`LINOR-S1`, siyosat qo’yilgan, DNS hali almashtirilmagan).

- `nslookup example.com 127.0.0.1` manzil qaytaradi.
- Siyosatdagi bloklangan domen uchun `nslookup <domen> 127.0.0.1` `0.0.0.0` qaytaradi.
- `nslookup -type=AAAA <bloklangan domen> ::1` `::` qaytaradi.

### Stage 2.4 — Tizim DNS sozlamasi, upstream va nosozlik rejimi

**Maqsad:** kompyuterning hamma DNS so’rovi proksi orqali o’tadi; agent ishlamay qolsa nima bo’lishi oldindan belgilangan.

1. `linor-win::netcfg::adapters()` `GetAdaptersAddresses` orqali har adapter uchun qaytaradi: `index`, `guid`, `name`, `up`, `dns_v4`, `dns_v6`, `gateway_v4`. `dhcp_dns(guid)` Stage 0.7 ning 4-pointidagi registry qiymatini o’qiydi. `set_dns(index, servers)` `Set-DnsClientServerAddress -InterfaceIndex <i> -ServerAddresses <...>` bilan, `reset_dns(index)` `-ResetServerAddresses` bilan ishlaydi.
2. `state\upstream_dns.json` shakli: `{ "adapters": { "<guid>": { "static_v4": [], "static_v6": [], "was_dhcp": true } }, "saved_ms": 0 }`. Adapterning asl sozlamasi birinchi marta, uning DNS’i loopback bo’lmagan paytda saqlanadi va keyin o’zgartirilmaydi.
3. Almashtirish (`guard_dns_apply`): har faol adapterda DNS `127.0.0.1` va `::1` bo’lmasa, avval asl qiymat saqlanadi, keyin shu ikki manzil o’rnatiladi. Faqat ikki shart birga bajarilganda ishlaydi: `policy_base.json` mavjud va tinglovchilar ochiq.
4. Tekshiruv sikli har 30 soniyada adapterlarni o’qiydi (PowerShell’siz) va 3-pointni takrorlaydi. Yangi adapter (masalan USB modem) paydo bo’lsa, uning DNS’i ham shu siklda almashtiriladi.
5. Upstream ro’yxati har siklda qayta hisoblanadi. `guard.upstream` bo’sh bo’lmasa, faqat shu manzillar. Aks holda, shu tartibda: har faol adapterning `dhcp_dns` qiymatlari; saqlangan `static_v4` va `static_v6`; standart shlyuzlar. Loopback manzillar va takrorlar olib tashlanadi, ko’pi bilan 4 ta qoladi. Ro’yxat bo’sh bo’lsa: `1.1.1.1` va `8.8.8.8`. `dhcp_dns_readable` `no` bo’lsa, birinchi manba tashlab ketiladi.
6. Tiklash (`guard_dns_restore`): `upstream_dns.json`dagi har adapter uchun `was_dhcp` `true` bo’lsa `reset_dns`, aks holda saqlangan statik manzillar o’rnatiladi. Bu funksiya `linor-win`da turadi, chunki uni launcher va o’rnatuvchi ham chaqiradi.
7. Yurak urishi: agent har 30 soniyada `tmp\heartbeat` fayliga joriy vaqtni yozadi. Siyosat qo’llanganda `counters.json`ga `fail_mode` maydoni yoziladi.
8. Launcher’ga `watchdog` buyrug’i qo’shiladi: `LinorAgent` ishlamayotgan bo’lsa ishga tushiradi; `heartbeat` 3 daqiqadan eski va `counters.json`dagi `fail_mode` `open` bo’lsa, `guard_dns_restore` chaqiradi va buni `launcher.log`ga yozadi; `closed` bo’lsa DNS’ga tegmaydi.
9. `ensure_state()`ga qadam qo’shiladi: `LinorWatchdog` vazifasi mavjud. Yaratish: `schtasks /Create /TN LinorWatchdog /SC MINUTE /MO 5 /RU SYSTEM /TR "\"<INSTALL_DIR>\linor-launcher.exe\" watchdog" /F`.
10. O’rnatuvchining `uninstall` buyrug’iga ikki qadam qo’shiladi: service to’xtagach `guard_dns_restore`; `schtasks /Delete /TN LinorWatchdog /F`.
11. `ensure_state()`ga yana bir qadam (`policy_base.json` mavjud bo’lsa): brauzerlarning shifrlangan DNS’i o’chiriladi, aks holda o’quvchi brauzer sozlamasidagi “Secure DNS” orqali DNS blokini chetlab o’tadi. `HKLM\SOFTWARE\Policies\Google\Chrome` va `HKLM\SOFTWARE\Policies\Microsoft\Edge` ichida `DnsOverHttpsMode` = `off` (REG\_SZ); `HKLM\SOFTWARE\Policies\Mozilla\Firefox\DNSOverHTTPS` ichida `Enabled` = 0 va `Locked` = 1 (REG\_DWORD). Siyosat yo’q bo’lsa va `uninstall`da bu qiymatlar o’chiriladi. Stage 5.5 shu qiymatlarni kengroq ro’yxat tarkibida boshqaradi.
12. Launcher: agent fayli topilmasa yoki ishga tushirib bo’lmasa, bu agent 1 kod bilan darhol tugagani kabi hisoblanadi (1.3 ning 7-pointi). Ketma-ket 10 ta nosozlikdan keyin `launcher.log`ga `crash_loop` yoziladi (soatiga bir martadan ko’p emas). Launcher bu holatda DNS’ga tegmaydi: `fail_mode` = `open` bo’lsa uni 8-pointdagi `watchdog` tiklaydi, `closed` bo’lsa internet agent tuzalguncha yopiq qoladi.
13. Testlar: upstream ro’yxatini hisoblash sof funksiya sifatida (kamida 8 ta holat); almashtirish kerakligini aniqlaydigan sof funksiya.

**Tekshiruv** (`LINOR-S1`).

- Siyosat qo’yilgach 30 soniya ichida `ipconfig /all`da DNS serverlar `127.0.0.1` va `::1`.
- Bloklangan sayt Chrome va Edge’da ochilmaydi, boshqa saytlar ochiladi.
- Administrator adapterning DNS’ini qo’lda `8.8.8.8` qilsa, 30 soniya ichida qaytariladi.
- `fail_mode` `closed`: service to’xtatilsa saytlar ochilmaydi; 5 daqiqa ichida `LinorWatchdog` service’ni qayta ishga tushiradi.
- `fail_mode` `open`: service o’chirib qo’yilsa (`sc config LinorAgent start= disabled` va to’xtatish), 8 daqiqa ichida internet ochiladi.
- `uninstall`dan keyin adapterlarning DNS sozlamasi asl holatida.
- Chrome va Edge sozlamalarida “Secure DNS” o’chirilgan va `Student` uni yoqa olmaydi; `chrome://policy` sahifasida `DnsOverHttpsMode` ko’rinadi.

### Stage 2.5 — Dars qatlami va shablonlar

**Maqsad:** o’qituvchi dars davomida qoidalarni vaqtincha o’zgartiradi; internet orqali faqat saqlangan shablon yoqiladi.

1. `guard.lesson.apply`: `args`da `layer` va `template_id`dan aynan bittasi bo’lishi shart (`bad_request`). `layer` faqat `via` = `Lan` bo’lganda qabul qilinadi (`lan_only`). `validate()` o’tgach `until_ms` hisoblanadi, `StoredLayer` `policy_lesson.json`ga yoziladi, dvigatel qayta quriladi, F.2 ning 5-bandi bajariladi, `layer_on` logga yoziladi.
2. `guard.lesson.apply` javobiga `effective` maydoni qo’shiladi: asosiy siyosat cheklovlaridan keyin amalda kuchga kirgan qism. Maydonlari va hisoblanishi (`L` so’ralgan qatlam, `B` asosiy siyosat): `mode` = `allowlist`, agar `L.mode` `allowlist` va `B.lesson.may_allowlist` `true` bo’lsa, aks holda `inherit`; `may_allow` = `B.lesson.may_allow` qiymati; `open_categories` = `L.open_categories` va `B.lesson.may_open_categories` kesishmasi; `dev_mode` = `true`, agar `L.dev_mode` va `B.lesson.may_dev_mode` ikkalasi `true` bo’lsa. Hisoblash `linor-core::policy::effective(base, layer)` sof funksiyasida turadi va har maydon uchun test yoziladi. O’qituvchi ilovasi so’ralgan qatlamni `effective` bilan solishtiradi (2.8).
3. `guard.lesson.clear` qatlamni o’chiradi va `layer_off`ni logga yozadi. 1 soniyali taymer `until_ms` yetganini tekshiradi. `end_lesson`ga qadam qo’shiladi: `sticky` `false` bo’lsa qatlam o’chiriladi.
4. `template.put`: hujjat `check_teacher_signed`dan o’tishi, `signer` `peer_pk`ga, `payload.owner_pk` `signer`ga teng bo’lishi, `layer` `validate()`dan o’tishi shart. Shu egada 50 ta shablon bo’lsa `too_large`. Fayl: `state\templates\<template_id>.json`.
5. `template.list` faqat chaqiruvchining shablonlarini qaytaradi. `template.delete` faqat o’z shablonini o’chiradi; topilmasa `not_found`.
6. Shablon bilan qo’llash: fayl o’qiladi; imzo to’g’ri va `signer` `peer_pk`ga teng bo’lishi tekshiriladi (ruxsatnoma muddati bu yerda tekshirilmaydi, chunki ulanishning o’zi amaldagi ruxsatnoma bilan tasdiqlangan). Boshqa egasining shabloni uchun `not_found`.
7. `status.get`da `guard.lesson_active` qatlam kuchda bo’lsa `true`.
8. Agent ishga tushganda F.2 ning 4-bandi bajariladi.
9. Testlar: LAN’da `layer` bilan qo’llash; `via` = `Net` bilan `layer` (`lan_only`) va `template_id` (muvaffaqiyat); ikkala maydon birga (`bad_request`); boshqa o’qituvchining shabloni; muddat tugashi; dars tugaganda tozalanish; `sticky` qatlam dars tugagach qolishi; 51-shablon.

**Tekshiruv.**

- `dev call` bilan `block: ["wikipedia.org"]` qatlami qo’llanadi: sayt 60 soniya ichida ochilmay qoladi; `guard.lesson.clear`dan keyin yana ochiladi.
- Dars yangilanmasa, `LESSON_TTL_MS`dan keyin qatlam o’zi o’chadi.

### Stage 2.6 — Loglar va jonli holat

**Maqsad:** agent F.5 bo’yicha log yuritadi va o’qituvchiga joriy holatni oqim qilib beradi.

1. Helper har 1 soniyada faol oynani aniqlaydi: `GetForegroundWindow`, `GetWindowThreadProcessId`, jarayon faylining nomi (kichik harfda) va `GetWindowTextW` sarlavhasi. O’zgarganda `active_window` yuboradi.
2. Helper `GetLastInputInfo` bilan harakatsizlikni kuzatadi: 120 soniya kiritish bo’lmasa `idle` `true`, kiritish qaytganda `false` yuboriladi.
3. Agent `status.active` maydonini shu xabarlardan to’ldiradi va `app` hodisasini F.5 dagi takrorni kesish qoidasi bilan yozadi. `logs.titles` `false` bo’lsa, sarlavha logda ham, `status`da ham bo’sh satr.
4. DNS loglari: `dns_ok` va `dns_block` F.5 dagi qoidalar bilan. Takrorni kesish xotiradagi lug’at bilan bajariladi (ko’pi bilan 5000 host; to’lsa eng eskisi chiqariladi).
5. `guard.now` uchun oxirgi 20 ta host halqa buferda saqlanadi: `{ ts_ms, host, action }`; ketma-ket bir xil host bitta yozuv bo’ladi.
6. `events.sub`: ochilganda darhol `status` yuboriladi; keyin holat o’zgarganda (250 ms yig’ib) va kamida har 5 soniyada; `blocked` hodisasi `dns_block` logga yozilgan paytda yuboriladi. Ichki tarqatish `tokio::sync::broadcast` bilan. Bitta agentda ko’pi bilan 4 ta `events.sub` oqimi; beshinchisi `busy`.
7. `log.pull` E.5 bo’yicha: `id > after_id` qatorlar o’sish tartibida; `via` = `Net` bo’lsa `limit` 500 ga kesiladi.
8. Kunlik tozalash vazifasi F.5 ning 5-bandi bo’yicha.
9. Testlar: takrorni kesish (`FakeClock` bilan); halqa bufer; `events.sub` avval `status`, keyin `blocked` yuboradi; `log.pull` sahifalash; `logs.sites` = `false` bo’lsa `dns_ok` yozilmaydi.

**Tekshiruv.**

- `dev call ... --op guard.now` faol dastur nomini va oxirgi hostlarni qaytaradi.
- Bloklangan saytga urinishdan keyin `log.pull`da `dns_block` qatori bor, `detail.rule` F.4 dagi sabablardan biri.
- 10 daqiqa oddiy ko’rishdan keyin `events` jadvalida bitta host uchun 5 daqiqada bittadan ortiq `dns_ok` yo’q.

### Stage 2.7 — O’qituvchi ilovasi: “Internet qoidalari”

**Maqsad:** admin xona siyosatini tahrirlaydi, imzolaydi va LAN orqali tarqatadi.

1. Baza `schema_version` 2 ga ko’tariladi (F.9).
2. `policies.draft` — `BasePolicy`ning `serial`, `room_id` va `issued_ms`siz JSON’i. Yangi xona uchun standart qiymatli qoralama yaratiladi.
3. Boshqaruvda “Internet qoidalari” varag’i, tepada xona tanlagich. Bo’limlar: rejim (`blocklist` yoki `allowlist`); uchta ro’yxat tahrirchisi (qat’iy blok, blok, ruxsat); xavfsiz qidiruv; YouTube rejimi; o’qituvchi vakolatlari (`lesson.may_allow`, `lesson.may_allowlist`); loglar (`logs.*`); qo’shimcha (`guard.upstream`, `guard.fail_mode`).
4. Ro’yxat tahrirchisi: bitta qoida qo’shish maydoni (`rule_normalize` buyrug’i kanonik shaklni yoki xatoni qaytaradi), qidirish, o’chirish, fayldan import. Import har qatorni shu tartibda tushunadi: `#` yoki `!` bilan boshlansa tashlab ketiladi; `0.0.0.0 <domen>` yoki `127.0.0.1 <domen>` shaklida bo’lsa domen olinadi; qolgani `normalize_rule`ga beriladi. Yakunda qo’shilgan, takror va xato qatorlar soni ko’rsatiladi.
5. Qoralama har o’zgarishdan 1 soniya keyin `policy_draft_set` bilan saqlanadi. Qoralama nashr qilingan siyosatdan farq qilsa, varaqda `policy.unpublished` belgisi turadi.
6. `policy_publish(room_id)`: Boshqaruv ochiq bo’lishi shart. `serial` = `published_serial` va `meta.policy_foreign_<room_id>` (boshqa admin nashr qilgan eng katta serial; yo’q bo’lsa 0) qiymatlarining kattasi + 1; `issued_ms` = hozir. `validate()`dan keyin hujjat tashkilot kaliti bilan imzolanadi va `published_doc`ga yoziladi. Keyin xonaning har onlayn kompyuteriga `linor/admin/1` orqali `policy.put` yuboriladi. Natija har kompyuter bo’yicha qaytadi; `audit`ga `policy_publish` yoziladi.
7. Tarqatish navbati: fon vazifasi har 30 soniyada barcha xonalardagi onlayn `active` kompyuterlarni ko’rib chiqadi. `agents.base_serial` `published_serial`dan kichik bo’lsa, saqlangan `published_doc` yuboriladi; muvaffaqiyatda `base_serial` yangilanadi. `conflict` kelsa, ilova `policy.get` bilan kompyuterdagi hujjatni oladi. U bizning `published_doc` bilan bir xil bo’lsa, `base_serial` yangilanadi. Boshqa hujjat bo’lsa (boshqa admin yuqoriroq serial bilan nashr qilgan): `base_serial` o’sha hujjatning seriali bo’ladi, `meta.policy_foreign_<room_id>` shu serialga ko’tariladi va xona `policy.foreign` ogohlantirishi bilan belgilanadi (unda imzolagan adminning ismi turadi). Ogohlantirishdagi “Qayta nashr qilish” tugmasi 6-pointni bajaradi. `bad_request` va `msg` = `serial_jump` kelsa (D.8 ning 1-qoidasi: hujjatni yordamchi admin imzolagan, kompyuter esa yangi yoki uzoq vaqt oflayn bo’lgan): shu hujjat bu kompyuterga qayta yuborilmaydi va xona `policy.serial_jump` ogohlantirishi bilan belgilanadi: siyosatni tashkilot kaliti bilan qayta nashr qilish kerak. Tashkilot kaliti bor ilovada ogohlantirishda “Qayta nashr qilish” tugmasi turadi (6-point; tashkilot kaliti imzolagan hujjat bunday kompyuterda ham qabul qilinadi); yordamchi admin ilovasida matn tashkilot egasiga murojaat qilishni aytadi. Boshqa har qanday xato kodida ham (`forbidden`, `bad_request`, `not_paired`) shu hujjat bu kompyuterga qayta yuborilmaydi va 8-pointdagi jadvalda xato kodi ko’rsatiladi. Faqat tarmoq xatosi yoki vaqt tugashida keyingi siklda qayta uriniladi. Rad etilganlar xotiradagi ro’yxatda saqlanadi (`agent_pk` → rad etilgan `serial`); `published_serial` o’zgarsa yozuv o’chadi. Bu vazifa Boshqaruv yopiq bo’lsa ham ishlaydi, chunki hujjat allaqachon imzolangan.
8. Varaq pastida kompyuterlar jadvali: nom, holat (yangi siyosat olgan, navbatda, oflayn, rad etilgan), olgan serial’i; rad etilgan bo’lsa xato kodi ham ko’rsatiladi.
9. “Boshqa xonadan nusxalash” tugmasi tanlangan xonaning qoralamasini joriy xonaga ko’chiradi.
10. “Qo’shimcha” bo’limida `guard.fail_mode` yonida ikkala tanlovning oqibati yozilgan (`policy.fail_mode_help` kaliti): `closed` — agent ishlamay qolsa shu kompyuterda internet ham ishlamaydi; `open` — agent 3 daqiqadan ko’p ishlamasa, 8 daqiqa ichida internet cheklovsiz ochiladi.
11. Buyruqlar: `rule_normalize`, `policy_draft_get`, `policy_draft_set`, `policy_import_rules`, `policy_publish`, `policy_status`, `policy_copy_from`.
12. Testlar: import tahlilchisi (uch format va xato qatorlar); nashr oqimi soxta agent bilan; serial har nashrda aynan 1 ga oshadi; navbat oflayn kompyuter onlayn bo’lgach yuboradi; `conflict`dan keyingi `policy.get` oqimi; `serial_jump` va boshqa rad javoblaridan keyin shu hujjat o’sha kompyuterga qayta yuborilmaydi.

**Tekshiruv.**

- Ro’yxatga sayt qo’shib nashr qilingach, ikkala VM’da 60 soniya ichida sayt ochilmaydi.
- Bitta VM o’chiq paytda nashr qilinadi; VM yoqilgach 60 soniya ichida jadvalda yangi serial ko’rinadi.
- O’qituvchi kompyuteri o’chiriladi, VM qayta yuklanadi: blok ishlashda davom etadi.

### Stage 2.8 — O’qituvchi ilovasi: dars paneli va jurnal

**Maqsad:** o’qituvchi dars davomida internetni boshqaradi va faollikni ko’radi.

1. Ulanish menejeri `status.get` so’rovlari o’rniga har ulangan kompyuterda `events.sub` oqimini ochadi. Agent `unsupported` qaytarsa, eski usul (so’rov) qoladi.
2. `DesiredState`ga `layer` maydoni qo’shiladi: `None`, `Inline(Layer)` yoki `Template(template_id)`. `resync` uni `guard.lesson.apply` bilan qo’llaydi; `None` bo’lsa `guard.lesson.clear`.
3. Xona sahifasida “Internet” paneli: saytni bloklash maydoni; saytga ruxsat berish maydoni; “Faqat shu saytlar” rejimi va uning ro’yxati; “Tozalash” tugmasi. Har o’zgarish `Layer`ni yangilaydi va hamma ulangan kompyuterga qo’llaydi. Ruxsat maydoni `lesson.may_allow` = `none` bo’lsa, rejim tugmasi `lesson.may_allowlist` = `false` bo’lsa o’chiq turadi va sababi ko’rsatiladi (nashr qilingan siyosatdan olinadi).
4. Qatlam qo’llangach har kompyuterdan kelgan `effective` (2.5) so’ralgan qatlam bilan solishtiriladi. Farq deb hisoblanadi: so’ralgan `mode` `allowlist`, `effective.mode` esa `inherit`; so’ralgan `allow` bo’sh emas, `effective.may_allow` esa `none`; so’ralgan `open_categories`dan biri `effective`da yo’q; so’ralgan `dev_mode` `true`, `effective.dev_mode` esa `false`. Farq bo’lsa panel tepasida `layer.partial` ogohlantirishi turadi va qaysi qism kuchga kirmagani sanab o’tiladi. Ogohlantirish qatlam tozalanguncha yoki to’liq qo’llanguncha turadi.
5. Shablonlar: joriy qatlam nom bilan saqlanadi (`templates` jadvali). Saqlanganda hujjat o’qituvchi kaliti bilan imzolanadi (`chain` = o’z ruxsatnomasi). Fon vazifasi har 30 soniyada shablonlarni LAN’da ko’ringan har `active` kompyuterga `template.put` bilan yuboradi va `template_sync`ga yozadi. Ruxsatnoma almashsa, hamma shablon qayta imzolanadi va `template_sync` tozalanadi.
6. Shablonni qo’llash: `DesiredState.layer` = `Template(id)`. O’chirish: bazadan o’chiriladi va onlayn kompyuterlarga `template.delete` yuboriladi.
7. Kartochkada faol dastur nomi va sarlavhasi ko’rinadi. Panelda “Bloklangan urinishlar” tasmasi: oxirgi 100 ta `blocked` hodisasi (vaqt, kompyuter, host, sabab matni `reason.<kod>` kalitidan). Har qatorda “Ruxsat berish” tugmasi hostni qatlamning `allow` ro’yxatiga qo’shadi; sabab `hard` bilan boshlansa yoki `may_allow` = `none` bo’lsa tugma o’chiq.
8. Kartochka bosilganda yon panel ochiladi: `guard.now` natijasi (faol dastur, oxirgi 20 host).
9. Log yig’ish: har ulangan kompyuter uchun har `LOG_SYNC_INTERVAL_MS`da `log.pull` (`after_id` = `agents.last_log_id`, `limit` 1000), qatorlar `events` jadvaliga yoziladi (takrorlar tashlab ketiladi), `last_log_id` yangilanadi.
10. “Jurnal” sahifasi (o’qituvchiga ham ochiq): filtrlar xona, kompyuter, sana oralig’i, tur (saytlar, bloklar, dasturlar, tizim), host bo’yicha qidiruv. Natija sahifalab chiqadi (200 qatordan, SQL `LIMIT` va `OFFSET`). Har so’rov `audit`ga `logs_view` bo’lib yoziladi (`target` = xona yoki kompyuter, `detail` = filtr).
11. Ilova ochilganda F.9 ning 5-bandi bajariladi.
12. Buyruqlar: `layer_set`, `layer_clear`, `template_save`, `template_list`, `template_delete`, `template_apply`, `guard_now`, `logs_query`.
13. Testlar: `Layer` yig’uvchi (blok va ruxsat qo’shish, takrorlar); shablonni qayta imzolash; log yig’ishda takror qatorlar; `logs_query` filtrlari; har `logs_query` bitta `audit` qatori yaratadi.

**Tekshiruv.**

- Dars davomida kiritilgan sayt ikkala VM’da 60 soniya ichida bloklanadi; dars tugagach 5 soniya ichida qatlam o’chadi.
- “Faqat shu saytlar” rejimida ro’yxatdan tashqari sayt ochilmaydi.
- Qat’iy blokdagi sayt uchun “Ruxsat berish” tugmasi o’chiq.
- Jurnalda VM’da ochilgan saytlar 2 daqiqa ichida ko’rinadi.

### Stage 2.9 — Phase 2 dars sinovi

**Maqsad:** cheklovlar haqiqiy darsda va chetlab o’tish urinishlarida ishlashini tekshirish.

1. `cargo xtask set-version 0.2.0`; paketlar yig’iladi; VM’larda o’rnatuvchi qayta ishga tushiriladi.
2. Quyidagi jadvaldagi har sinov bajariladi, natijasi `docs/TESTLOG.md`ga yoziladi.
3. Haqiqiy sinfda bitta dars: o’qituvchi “Faqat shu saytlar” rejimini ishlatadi; shikoyat va kuzatuvlar yoziladi.
4. `v0.2.0` tegi, `p2-ok` snapshot.

| Sinov | Kutilgan natija |
| --- | --- |
| Admin kompyuteri o’chiq, o’quvchi kompyuteri qayta yuklanadi | asosiy siyosat ishlaydi |
| O’qituvchi qat’iy blokni ochishga urinadi | ochilmaydi |
| O’qituvchi yumshoq blokni ochadi (`may_allow` = `soft`) | dars davomida ochiladi, darsdan keyin yana yopiq |
| O’qituvchi ilovasi kutilmaganda yopiladi | `LESSON_TTL_MS` + 5 soniya ichida dars qatlami o’chadi |
| Google, Bing, DuckDuckGo, Yandex’da nomaqbul so’rov | natijalar filtrlangan (Stage 0.7 da `yes` bo’lganlari) |
| `guard.youtube` = `strict` | YouTube cheklangan rejimda ochiladi |
| `Student` DNS sozlamasini o’zgartirishga urinadi | huquq yetmaydi |
| `Student` brauzerda “Secure DNS”ni yoqishga urinadi (Chrome, Edge, Firefox) | sozlama qulflangan; bloklangan sayt ochilmaydi |
| Telefon USB modem qilib ulanadi | 30 soniya ichida uning DNS’i ham almashtiriladi |
| 1000 ta ketma-ket DNS so’rov (skript) | proksi qo’shadigan o’rtacha kechikish 5 ms dan kam |
| Agent qayta-qayta yiqiladi (administrator `bin\<versiya>\linor-agent.exe` faylini vaqtincha qayta nomlaydi), `fail_mode` = `closed` | internet yopiq qoladi; o’qituvchi ilovasida kompyuter oflayn; fayl qaytarilgach 30 soniya ichida hammasi tiklanadi |
| Xuddi shu holat, `fail_mode` = `open` | 8 daqiqa ichida internet cheklovsiz ochiladi; fayl qaytarilgach 60 soniya ichida blok yana ishlaydi |
| “Faqat shu saytlar” rejimi taqiqlangan xonada (`may_allowlist` = `false`) o’qituvchi uni yoqadi | panelda ogohlantirish chiqadi; rejim kuchga kirmagani aniq ko’rinadi |
| Agentning dars paytidagi sarfi | jami 150 MB dan kam; protsessor o’rtacha 3% dan kam |
| Jurnal | so’rov satri (`?` dan keyingi qism) hech bir qatorda yo’q; har ko’rish `audit`da bor |
| `logs.titles` = `false` | oyna sarlavhalari na logda, na kartochkada |
| Ma’lum cheklov: boshqa brauzerlar (Opera, Yandex va boshqalar) | ularning ichki shifrlangan DNS’i Stage 5.6 gacha yopilmaydi; sinov kompyuterlarida bunday brauzer o’rnatilmagan bo’lishi kerak |

## Phase 3 — Yangilash va Freeze

Bu Phase oxirida admin agentlarni LAN orqali imzolangan paket bilan yangilaydi va xona kompyuterlarini muzlatadi: har qayta yuklashda disk asl holatiga qaytadi, Linor ma’lumotlari va o’quvchi papkasi esa saqlanadi.

**Natija:** versiya `0.3.0`. **Kirish sharti:** Phase 2 dars sinovi o’tgan; `docs/DECISIONS.md`da `uwf_ok` = `yes` (aks holda faqat Stage 3.1–3.3 bajariladi). **Tartib sababi:** yangilash muzlatishdan oldin quriladi, chunki muzlatilgan kompyuterga o’rnatuvchini qayta ishga tushirish noqulay.

### Stage 3.1 — Reliz kaliti va yangilanish paketi

**Maqsad:** F.8 dagi paketni yasaydigan va tekshiradigan kod.

1. C.4 ga qo’shimcha: `cargo xtask release-keygen --out <fayl>` 32 baytli seed’ni hex ko’rinishida faylga yozadi va ochiq kalitni chop etadi.
2. Odam bu buyruqni bajaradi, faylni repozitoriydan tashqarida saqlaydi va ikki joyga zaxiralaydi. Chop etilgan ochiq kalit `consts.rs`dagi `RELEASE_PK`ga yoziladi. Shu faylga `MIN_LAUNCHER = "0.1.0"` konstantasi qo’shiladi.
3. `linor-core`ga `update` moduli va `zip` bog’liqligi qo’shiladi. `UpdateManifest` — F.8 dagi payload turi.
4. `verify_package(reader, release_pk, current_version, launcher_version) -> Result<UpdateManifest, UpdateError>` F.8 ning 2–9-shartlarini shu tartibda tekshiradi. `UpdateError` ichida buzilgan shart raqami turadi. `current_version` `None` bo’lsa, 5-shart o’tkazib yuboriladi (o’qituvchi ilovasi paketni faqat ko’rib chiqayotganda).
5. `cargo xtask package-update --key <fayl>`: binarlarni `package-student` kabi yig’adi; har faylning hajmi va xeshidan manifest tuzadi (`version` workspace versiyasi, `min_launcher` = `MIN_LAUNCHER`); manifestni kalit bilan imzolaydi; `dist/update/linor-student-<versiya>.lnrpkg` arxivini yozadi.
6. Testlar: test kaliti bilan yasalgan paket tekshiruvdan o’tadi; 2–9-shartlarning har biri uchun bittadan buzilgan paket to’g’ri shart raqami bilan rad etiladi (8 ta test).

**Tekshiruv.**

- `cargo xtask package-update --key <fayl>` `.lnrpkg` yaratadi; arxiv ichida `manifest.json` va `files/` bor.
- `git status` reliz kaliti faylini ko’rsatmaydi.

### Stage 3.2 — Agentda yangilanish va launcher’da qaytarish

**Maqsad:** agent paketni qabul qiladi, dars yo’q paytda yangi versiyaga o’tadi; yangi versiya ishlamasa launcher eskisiga qaytaradi.

1. `OPS` jadvaliga Phase 3 qatorlari qo’shiladi. `update.put` baytlarni qabul qilishdan oldin tekshiradi: manifest imzosi `RELEASE_PK` bilan to’g’ri (`bad_request`); versiya joriy versiyadan katta (`conflict`); `size` 200 MiB dan oshmaydi (`too_large`); `DATA_DIR` diskida `size`ning 3 baravaridan ko’p bo’sh joy bor (`internal`).
2. Qabul qilish: ikkilik freymlar `updates\<versiya>.lnrpkg.part` fayliga yoziladi va yo’l-yo’lakay SHA-256 hisoblanadi. Mijoz yozish tomonini yopgach F.8 ning 1-sharti tekshiriladi, fayl `.lnrpkg` deb qayta nomlanadi, keyin `verify_package` chaqiriladi. Har qanday xatoda fayl o’chiriladi.
3. O’rnatish: fayllar `bin\<versiya>.tmp\` papkasiga ochiladi, keyin papka `bin\<versiya>\` deb qayta nomlanadi. Javob `{ version }`.
4. O’tish: dars faol bo’lmasa darhol, aks holda dars tugagach bajariladi. Tartibi: `previous.txt` = joriy versiya; `current.txt` = yangi versiya (ikkalasi atomik); `update` hodisasi `result` = `switching` bilan; helper va UI jarayonlari to’xtatiladi; agent 75 kod bilan tugaydi.
5. Yangi versiya birinchi marta ishga tushganda `update` hodisasini `result` = `ok` bilan yozadi (belgi: `meta.last_version` joriy versiyadan farq qiladi).
6. Launcher’da qaytarish: agent ishga tushganidan keyin 120 soniya o’tmay 0 va 75 dan boshqa kod bilan tugasa, bu “erta nosozlik”. Ketma-ket 3 ta erta nosozlikdan keyin, `previous.txt` mavjud va joriy versiyadan farq qilsa: `current.txt` = `previous.txt` qiymati, `previous.txt` o’chiriladi, `launcher.log`ga `rollback` yoziladi.
7. Qaytarilgan versiya qayta o’rnatilmaydi. Launcher qaytarish paytida nosoz versiya raqamini `counters.json`dagi `bad_versions` ro’yxatiga qo’shadi (ko’pi bilan 10 ta; ortig’ida eng eskisi chiqariladi). `update.put` baytlarni qabul qilishdan oldin manifestdagi versiyani shu ro’yxatdan qidiradi; topilsa `conflict` (`msg` = `rolled_back`) qaytaradi.
8. Tozalash: agent 120 soniya ishlagach `bin\` ichida `current.txt` va `previous.txt`dagi versiyalardan boshqa papkalarni va `updates\` ichidagi barcha fayllarni o’chiradi.
9. Sinov uchun `linor-agent`ga `crash_on_start` nomli cargo xususiyati qo’shiladi: yoqilgan bo’lsa agent ishga tushgach 2 soniyada 1 kod bilan tugaydi. Bu xususiyat faqat qaytarish sinovi uchun paket yig’ishda ishlatiladi.
10. Testlar: vaqtinchalik `DATA_DIR` bilan to’liq oqim (qayta ishga tushirish trait orqali almashtiriladi); buzilgan uzatish; eski versiya; dars paytida kechiktirish; launcher’ning qaytarish qarori sof funksiya sifatida (chiqish kodlari ketma-ketligi → qaror).

**Tekshiruv** (`LINOR-S1`, `dev call` yoki 3.3 dagi oyna bilan).

- `0.3.1` deb yig’ilgan paket yuboriladi: 30 soniya ichida `hello` javobida `agent_ver` `0.3.1`.
- Boshqa kalit bilan imzolangan paket `bad_request` qaytaradi.
- `crash_on_start` bilan yig’ilgan `0.3.2` paketi yuboriladi: 1 daqiqa ichida agent `0.3.1`ga qaytadi, `launcher.log`da `rollback` bor.

### Stage 3.3 — O’qituvchi ilovasi: “Yangilash”

**Maqsad:** admin paketni tanlaydi va xonalarga tarqatadi.

1. Boshqaruvda “Yangilash” varag’i. “Paketni tanlash” tugmasi `.lnrpkg` faylini ochadi, `verify_package` bilan tekshiradi (`current_version` = `None`) va versiya, sana, fayllar ro’yxatini ko’rsatadi. Paket nusxasi `TEACHER_DIR\updates\`ga saqlanadi; u yerda faqat oxirgi paket turadi.
2. Jadval: barcha xonalardagi kompyuterlar, joriy versiyasi va holati (yangi, eskirgan, yuborilmoqda, dars tugashini kutmoqda, oflayn, xato).
3. `update_push(targets)`: har onlayn, versiyasi eski kompyuterga `linor/admin/1` orqali `update.put`; fayl 1 MiB li freymlarda yuboriladi; bir vaqtda ko’pi bilan 4 ta yuklash; har kompyuter bo’yicha foiz ko’rsatiladi. `audit`ga `update_push` yoziladi.
4. “Avval bitta kompyuterda sinash” tugmasi faqat tanlangan bitta kompyuterga yuboradi. “Hammasiga” tugmasi kamida bitta kompyuter yangi versiyada 2 daqiqa onlayn turganidan keyin yoqiladi.
5. “Avtomatik tarqatish” belgilangan bo’lsa (`meta.update_auto`), fon vazifasi har 30 soniyada LAN’da ko’ringan eski versiyali kompyuterlarga saqlangan paketni yuboradi.
6. `update.put` `conflict` va `msg` = `rolled_back` qaytarsa: kompyuter holati “qaytarilgan (nosoz paket)” bo’ladi va shu paket unga boshqa yuborilmaydi. Bunday javob birinchi marta kelganda avtomatik tarqatish butun paket uchun o’chiriladi (`meta.update_auto` = `false`) va varaq tepasida `update.rolled_back` ogohlantirishi ko’rsatiladi: paket nosoz, yangi versiya kerak.
7. Agent `bad_request` qaytarsa va `msg` 6 bo’lsa (launcher eski), `update.need_setup` matni ko’rsatiladi: bu kompyuterda o’rnatuvchini qayta ishga tushirish kerak.
8. Buyruqlar: `update_load_package`, `update_status`, `update_push`, `update_auto_set`.
9. Testlar: paket yuklashda har xato kodi to’g’ri matnga aylanadi; parallel yuklash chegarasi; avtomatik tarqatish oflayn kompyuter qaytganda yuboradi.

**Tekshiruv.**

- Ikkala VM oynadan yangilanadi; jadvalda yangi versiya ko’rinadi.
- Dars faol paytda yuborilgan yangilanish “dars tugashini kutmoqda” holatida turadi va dars tugagach 30 soniya ichida o’rnatiladi.

### Stage 3.4 — UWF o’ramasi va `freeze.get`

**Maqsad:** UWF holatini ishonchli o’qish va boshqarish uchun yagona modul.

1. `linor-win::ps::run_json::<T>(script, timeout)`: `powershell.exe -NoProfile -NonInteractive -ExecutionPolicy Bypass -Command <skript>`ni ishga tushiradi va stdout’dagi JSON’ni o’qiydi. Skript oxirida `ConvertTo-Json -Compress -Depth 4` bo’lishi shart. `linor-win::kf` shu funksiyaga o’tkaziladi.
2. `linor-win::uwf::status() -> UwfStatus`: `feature_enabled`, `current_enabled`, `next_enabled`, `volume_current`, `volume_next` (C: diskining himoyasi), `overlay { kind, max_mb, used_mb }`, `servicing`. Qiymatlar Stage 0.6 ning 4-pointidagi sinflardan olinadi; xususiyat nomlari `docs/spikes/uwf-cim.json`dan ko’chiriladi.
3. Boshqaruv funksiyalari `C:\Windows\System32\uwfmgr.exe` orqali: `filter_enable()`, `filter_disable()`, `protect_volume()`, `add_file_exclusion(path)`, `add_registry_exclusion(key)`, `set_overlay(kind, size_mb)`, `set_thresholds(warn_mb, crit_mb)`, `servicing_enable()`, `registry_commit(key, value)` (`uwfmgr.exe registry commit "<key>" <value>`: overlay’dagi bitta registry qiymatini diskka saqlaydi; 3.5 ning 6-pointi). Chiqish kodi 0 bo’lmasa, xato stdout va stderr matni bilan qaytadi.
4. Barcha funksiyalar `Uwf` trait’i ortida turadi; agent testlarida soxta amalga oshirish ishlatiladi.
5. `freeze.get`: `current` = `frozen`, agar `current_enabled` va `volume_current` ikkalasi `true` bo’lsa; `thawed`, agar xususiyat yoqiq bo’lib, bu shart bajarilmasa; `unavailable`, agar xususiyat o’chiq yoki o’qishda xato bo’lsa. `next` xuddi shunday, keyingi sessiya qiymatlaridan. `thaw_boots_left` `counters.json`dan.
6. `status.get`dagi `freeze` maydoni keshdan to’ldiriladi. Kesh agent ishga tushganda, har `freeze.set`dan keyin va 3.6 dagi siklda yangilanadi. Xususiyat yoqiq bo’lsa `caps`ga `freeze` qo’shiladi.
7. Testlar: `uwf-cim.json`dan olingan namunalar `crates/linor-win/tests/fixtures/`ga qo’yiladi; ulardan `UwfStatus` to’g’ri tuzilishi tekshiriladi (muzlatilgan, eritilgan, xususiyat o’chiq).

**Tekshiruv.**

- `dev call ... --alpn admin --op freeze.get` VM’ning haqiqiy holatini qaytaradi (qo’lda `uwfmgr get-config` bilan solishtiriladi).

### Stage 3.5 — Muzlatishni sozlash va `freeze.set`

**Maqsad:** admin buyrug’i bilan kompyuter muzlatiladi yoki belgilangan sondagi yuklashga eritiladi.

1. `freeze_configure(policy.freeze)` faqat filtr hozir o’chiq paytda ishlaydi va takror chaqirilsa zarar qilmaydi. Qadamlari, shu tartibda:
   - `C:\LinorData` papkasi `linor-win::fs::ensure_root_dir(path, sddl)` bilan tayyorlanadi. SDDL `consts.rs`dagi `LINOR_DATA_SDDL` konstantasi: `O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;;0x1200af;;;BU)(A;OICIIO;0x1301bf;;;BU)`. Funksiya avval `CreateDirectoryW`ni shu SDDL’dan olingan xavfsizlik tavsifi bilan chaqiradi (`ConvertStringSecurityDescriptorToSecurityDescriptorW`); papka yaratilsa ish tugaydi. `ERROR_ALREADY_EXISTS` qaytsa, yo’l `CreateFileW` bilan ochiladi (kirish huquqi `READ_CONTROL | WRITE_DAC | WRITE_OWNER`, bayroqlar `FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT`) va `GetFileInformationByHandle` bilan tekshiriladi. Reparse point bo’lsa (junction yoki simvolik havola): handle yopiladi, `RemoveDirectoryW` havolaning o’zini o’chiradi (nishoniga tegmaydi) va funksiya boshidan takrorlanadi (ko’pi bilan 3 marta). Oddiy papka bo’lsa: egasi va DACL shu handle orqali `SetKernelObjectSecurity` bilan qo’yiladi (`OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION`). Yo’l bo’yicha emas, handle bo’yicha ishlangani uchun tekshiruv bilan o’zgartirish orasida papkani almashtirib bo’lmaydi; papka ichidagi narsalarga tegilmaydi. Xato bo’lsa logga yoziladi va `freeze_configure` davom etadi. Natijada oddiy foydalanuvchi papka ichida fayl va papka yarata oladi va ichidagilarni o’zgartira oladi, lekin `C:\LinorData`ning o’zini o’chira yoki qayta nomlay olmaydi. Bu A.5 ning 7-bandidagi yagona istisno. Shu funksiya `ensure_state()`da agent har ishga tushganda ham bir marta chaqiriladi, shunda papka muzlatish sozlanmagan kompyuterda ham mavjud bo’ladi.
   - Overlay turi `freeze.overlay_type`dan. Hajmi: `freeze.overlay_mb` 0 dan katta bo’lsa o’sha; aks holda `disk` uchun C: diskidagi bo’sh joyning yarmi (4096 dan kam emas, 20480 dan ko’p emas), `ram` uchun umumiy xotiraning to’rtdan biri (1024 dan kam emas, 4096 dan ko’p emas).
   - Chegaralar: `warn_mb` va `crit_mb` hajmning `freeze.warn_pct` va `freeze.crit_pct` foizi.
   - `protect_volume()`.
   - Fayl istisnolari: `DATA_DIR`, `C:\LinorData`, `C:\Program Files\Windows Defender`, `C:\ProgramData\Microsoft\Windows Defender`. Registry istisnosi: `HKLM\SOFTWARE\Microsoft\Windows Defender`.
   - `docs/DECISIONS.md`dagi `boot_fix` qiymati `bootstatuspolicy` bo’lsa: `bcdedit /set {default} bootstatuspolicy ignoreallfailures`. `bootstat_exclusion` bo’lsa: `C:\Windows\bootstat.dat` fayl istisnosi. Bu qiymat `consts.rs`da `UWF_BOOT_FIX` konstantasi bo’lib turadi.
   - `C:\Users\Public\Desktop\` papkasida `C:\LinorData`ga yorliq yaratiladi (PowerShell `WScript.Shell` orqali), nomi `freeze.folder_name` kaliti matni.
   - Tez ishga tushirish o’chiriladi: `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Power` ichida `HiberbootEnabled` = 0 (REG\_DWORD). Usiz kompyuter “o’chirish” orqali o’chirilganda overlay tozalanmaydi.
   - `frozen_profile_apply()` chaqiriladi (6-point): profil filtr yoqilishidan oldin diskka yoziladi.
2. `freeze.set`, `mode` = `frozen`: xususiyat o’chiq bo’lsa `bad_request`. Filtr hozir o’chiq bo’lsa `freeze_configure`, keyin `filter_enable()`. `thaw_boots_left` = 0.
3. `freeze.set`, `mode` = `thawed`: `filter_disable()` (keyingi yuklashdan kuchga kiradi); `thaw_boots_left` = `thaw_boots`.
4. Ikkala holatda `freeze` hodisasi logga yoziladi. `reboot` `true` bo’lsa: UI’ga `notice` (`code` = `reboot_soon`) yuboriladi va `shutdown.exe /r /t 30` bajariladi.
5. Yuklash hisoblagichi. Agent ishga tushganda tizim yuklangan vaqtni `meta.last_boot_ms` bilan solishtiradi; farq 60 soniyadan katta bo’lsa, bu yangi yuklash va `last_boot_ms` yangilanadi. Yangi yuklashda: holat `thawed` va `thaw_boots_left` 0 dan katta bo’lsa, u 1 ga kamaytiriladi; 0 ga tushsa `filter_enable()` chaqiriladi va `freeze` hodisasi yoziladi. Natijada `thaw_boots` = 1 aynan bitta eritilgan yuklashni beradi; `thaw_boots` = 0 admin qayta muzlatmaguncha eritilgan qoladi.
6. Muzlatish profili. Maqsad: muzlatilgan kompyuter har yuklashda bir xil yangilanishlarni qaytadan yuklab olib, overlay va tarmoqni band qilmasligi. Profil diskka kompyuter hali eritilgan paytda yoziladi, shunda u muzlatilgan yuklashning birinchi soniyasidan kuchda bo’ladi va agent ishga tushishini kutmaydi. `frozen_profile_apply()` qadamlari: (1) `HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU` ichida `NoAutoUpdate` = 1 (REG\_DWORD); (2) `HKLM\SOFTWARE\Policies\Microsoft\WindowsStore` ichida `AutoDownload` = 2 (REG\_DWORD); (3) nomi `GoogleUpdate` yoki `MicrosoftEdgeUpdate` bilan boshlanadigan rejalashtirilgan vazifalar o’chirib qo’yiladi: ro’yxat PowerShell bilan olinadi (`ConvertTo-Json -InputObject @(Get-ScheduledTask | Where-Object { $_.TaskName -like 'GoogleUpdate*' -or $_.TaskName -like 'MicrosoftEdgeUpdate*' } | Select-Object TaskPath, TaskName, @{n='Enabled';e={$_.Settings.Enabled}})`), har biri `schtasks.exe /Change /TN "<TaskPath><TaskName>" /DISABLE` bilan o’chiriladi; (4) `HKLM\SYSTEM\CurrentControlSet\Services` ichida nomi `gupdate`, `GoogleUpdater` yoki `edgeupdate` bilan boshlanadigan har service uchun `sc.exe stop <nom>` va `sc.exe config <nom> start= disabled`. Birinchi o’zgartirishdan oldin avvalgi holat `state\frozen_profile.json`ga yoziladi: ikkala registry qiymati (bor-yo’qligi va qiymati), har vazifa (`TaskPath`, `TaskName`, `Enabled`), har service (nomi, registry’dagi `Start` va `DelayedAutostart`). Faylda bor yozuv qayta yozilmaydi; keyinroq paydo bo’lgan vazifa yoki service faylga qo’shiladi. Funksiya takror chaqirilsa zarar qilmaydi va to’rt qadamning har biri bo’yicha biror narsani o’zgartirgan-o’zgartirmaganini qaytaradi; natija logga `frozen_profile` yozuvi bo’lib tushadi: `changed` (birorta qadam o’zgartirgan bo’lsa `true`) va `committed` (quyidagi diskka saqlash bajarilgan bo’lsa `true`). `frozen_profile_revert()` fayl bo’yicha hammasini avvalgi holatiga qaytaradi (service uchun `sc.exe config <nom> start= auto`, `delayed-auto`, `demand` yoki `disabled`; yo’qolgan vazifa yoki service o’tkazib yuboriladi) va faylni o’chiradi; fayl yo’q bo’lsa hech narsa qilmaydi. Qaysi biri chaqirilishi `ensure_state()`da, yuklash hisoblagichidan (5-point) keyin, `freeze.get`dagi `current` va `next` bo’yicha aniqlanadi va holat o’zgarmaguncha takrorlanmaydi: `UwfStatus.servicing` `true` bo’lsa (xizmat oynasi, 3.8) faqat (1) va (2) dagi qiymatlar o’chiriladi, boshqa hech narsa qilinmaydi; aks holda `next` = `frozen` bo’lsa `frozen_profile_apply()`; `current` va `next` ikkalasi `thawed` bo’lsa `frozen_profile_revert()`; qolgan holatda (`current` = `frozen`, `next` = `thawed`) hech narsa. `frozen_profile_apply()` `current` = `thawed` paytda chaqirilsa, o’zgarishlar diskka tushadi va muzlatilgan holatga o’tadi. `current` = `frozen` paytda chaqirilsa, ular overlay’ga yoziladi (profil diskda bo’lmay qolgan holatlar uchun zaxira yo’l); shunda (1) yoki (2) o’zgartirilgan bo’lsa, o’sha qiymat darhol diskka ham saqlanadi: `Uwf::registry_commit(<kalit>, <qiymat nomi>)` (3.4 ning 3-pointi). `consts.rs`dagi `UWF_REGISTRY_COMMIT` konstantasi `docs/DECISIONS.md`dagi `registry_commit_ok` bo’yicha qo’yiladi (`yes` bo’lsa `true`); u `false` bo’lsa bu qadam bajarilmaydi. Buyruq xato qaytarsa logga yoziladi va agent davom etadi. (3) va (4) dagi o’zgarishlar diskka saqlanmaydi. Oqibati: “doimiy” eritilgan kompyuterda Windows va brauzerlar odatdagidek yangilanadi; sanoqli eritishning oxirgi yuklashida (undan keyingi yuklash muzlatilgan) avtomatik yangilanishlar o’chiq turadi; Windows yangilanishlari xizmat oynasida o’rnatiladi. Xizmat oynasi (1) va (2) ni diskdan olib tashlagani uchun undan keyingi birinchi muzlatilgan yuklashda agent ularni qayta yozadi va diskka saqlaydi (`changed` = `true`, `committed` = `true`); ikkinchi yuklashdan boshlab ular yana agent ishga tushishidan oldin kuchda bo’ladi (`changed` = `false`). Diskka saqlash o’chirilgan yoki xato bergan bo’lsa, bu ikki qiymat keyingi eritish va muzlatishgacha har yuklashda overlay’ga yoziladi. Chrome va Edge yangilanishi siyosat bilan emas, vazifa va service orqali to’xtatiladi, chunki ularning yangilanish siyosatlari domenga ulanmagan kompyuterda hisobga olinmaydi. Defender ta’riflari eskirib qolmasligi uchun agent profil qo’llangan sessiyada yuklashdan 10 daqiqa o’tgach va keyin har 24 soatda `C:\Program Files\Windows Defender\MpCmdRun.exe -SignatureUpdate` buyrug’ini ishga tushiradi (ta’riflar 1-pointdagi istisnolar tufayli saqlanib qoladi). Yangilash tartibi haqidagi eslatma “Muzlatish” varag’ida turadi (3.7).
7. UI’da `notice` xabari: `code` bo’yicha `notice.<code>` kalitidagi matn 1.6 dagi xabar oynasida ko’rsatiladi. Muzlatilgan holatda foydalanuvchi kirganda bir marta `frozen_info` yuboriladi (fayllarni saqlanadigan papkaga saqlash haqida).
8. O’rnatuvchining `uninstall` buyrug’i filtr yoqiq bo’lsa to’xtaydi: chiqish kodi 6, matn `setup.frozen`.
9. Eslatma kodga izoh sifatida yoziladi: muzlatilgan holatda `ensure_state()` qilgan tizim o’zgarishlari qayta yuklashda yo’qoladi, shuning uchun u har yuklashda to’liq bajariladi. `DATA_DIR` ichidagi hamma narsa saqlanadi.
10. Testlar (soxta `Uwf` bilan): avtomatik hajm funksiyasi; hisoblagich funksiyasi (`thaw_boots` 0, 1, 3); `freeze.set` ikkala rejimda to’g’ri chaqiruvlar ketma-ketligini beradi; xususiyat o’chiq holat; muzlatish profili uchun amalni tanlaydigan sof funksiya (`servicing`, `current` va `next`ning har kombinatsiyasi: ikki qiymatni o’chirish, qo’llash, qaytarish yoki hech narsa); muzlatilgan sessiyada (1) yoki (2) o’zgarganda `registry_commit` aynan o’sha qiymatlar uchun chaqiriladi, diskka saqlash o’chirilgan bo’lsa chaqirilmaydi.

**Tekshiruv** (`LINOR-S2`, snapshot olingan).

- `freeze.set` `frozen` va `reboot` bilan: qayta yuklashdan keyin `freeze.get` `frozen`.
- Ish stolidagi fayl qayta yuklashda yo’qoladi; saqlanadigan papkadagi fayl qoladi.
- Muzlatilgan holatda yuborilgan yangi siyosat qayta yuklashdan keyin ham kuchda.
- `thawed`, `thaw_boots` = 1: birinchi yuklashda o’rnatilgan dastur ikkinchi yuklashdan keyin ham bor, kompyuter esa yana muzlatilgan.
- Muzlatilgan holatda qulflash va DNS blok ishlaydi.
- Qayta yuklashdan keyin Defender ta’riflarining versiyasi oldingidan eski emas.
- Kompyuter qayta yuklash bilan emas, “o’chirish” bilan o’chirilib yoqilganda ham ish stolidagi fayl yo’qoladi.
- `Student` nomidan `rmdir C:\LinorData` va `ren C:\LinorData X` buyruqlari rad etiladi.
- Muzlatilgan holatda ketma-ket ikki yuklashdan keyin Windows Update va brauzer yangilanishi yuklab olinmagan; overlay sarfi birinchi yuklashdagidan sezilarli katta emas.
- Sinov (muzlatilmagan holatda): administrator `C:\LinorData`ni o’chiradi, keyin `Student` nomidan shu nomli oddiy papka va ichida bitta fayl yaratiladi. Agent qayta ishga tushgach papka egasi `BUILTIN\Administrators`; `icacls C:\LinorData` chiqishida `BUILTIN\Users` uchun ikki qator bor (biri faqat shu papkaga, biri faqat ichidagilarga); fayl joyida.
- Sinov (muzlatilmagan holatda): administrator `C:\LinorData`ni o’chiradi, keyin `Student` nomidan `mklink /J C:\LinorData C:\Windows\Temp` bajariladi. Agent qayta ishga tushgach junction o’chirilgan, o’rnida oddiy papka turadi va `C:\Windows\Temp` huquqlari o’zgarmagan.
- Muzlatilgan sessiyada va sanoqli eritishning oxirgi yuklashida `Get-ScheduledTask` va `Get-Service` chiqishida Chrome va Edge yangilovchilari o’chiq; “doimiy” eritilgan sessiyada avvalgi holatida. Nomlar andozaga mos kelmasa, haqiqiy nomlar `docs/DECISIONS.md`ga yoziladi va 6-pointdagi andozalar shunga moslab tuzatiladi.
- Muzlatishdan keyingi yuklashlarda agent logidagi `frozen_profile` yozuvida `changed` = `false`: profil diskda turgani uchun agent hech narsani o’zgartirmagan.

### Stage 3.6 — Overlay nazorati

**Maqsad:** vaqtinchalik xotira to’lishidan oldin o’quvchi va o’qituvchi ogohlantiriladi.

1. Holat `frozen` bo’lganda har 120 soniyada `uwf::status()` o’qiladi va sarf foizi hisoblanadi.
2. Daraja: `normal`, `warning` (`warn_pct` va undan yuqori), `critical` (`crit_pct` va undan yuqori). Pastga qaytish faqat chegaradan 5 foiz punkt pastga tushganda yuz beradi.
3. `warning`ga o’tishda: `overlay` hodisasi logga va `events.sub`ga; UI’ga `notice` (`code` = `overlay_warning`).
4. `critical`ga o’tishda: log va hodisa; UI’ga `notice` (`code` = `overlay_critical`, 120 soniyalik sanoq bilan); 120 soniyadan keyin `shutdown.exe /r /t 0`.
5. Disk nazorati (holatdan qat’i nazar). Har 5 daqiqada C: diskidagi bo’sh joy `GetDiskFreeSpaceExW` bilan o’qiladi va xotirada saqlanadi (`disk_free_mb()`); papka ichi aylanib chiqilmaydi (A.5 ning 7-bandi). Bo’sh joy 5 GB dan kamga tushganda bir marta (6 GB dan oshgach yana kuzatiladi): `overlay` hodisasi logga va `events.sub`ga yuboriladi (`level` = `disk_low`; `used_mb` va `max_mb` oxirgi o’qilgan overlay qiymatlari, muzlatilmagan bo’lsa 0) va UI’ga `notice` (`code` = `disk_low`) yuboriladi. `freeze.get` javobiga `disk_free_mb` maydoni qo’shiladi. Saqlanadigan papkaga qat’iy kvota qo’yilmaydi; bu Z.3 da qayd etilgan.
6. Testlar: daraja funksiyasi (o’tishlar va 5 punktlik farq).

**Tekshiruv.**

- Ish stoliga katta fayl yozilganda `warning` xabari chiqadi va o’qituvchi ilovasida ko’rinadi.
- `critical`da kompyuter sanoqdan keyin qayta yuklanadi va sarf nolga yaqin bo’ladi.

### Stage 3.7 — O’qituvchi ilovasi: “Muzlatish”

**Maqsad:** admin xonaning muzlatish holatini ko’radi va boshqaradi.

1. Boshqaruvda “Muzlatish” varag’i, xona bo’yicha jadval: kompyuter, hozirgi holat, keyingi yuklashdagi holat, qolgan eritilgan yuklashlar, overlay sarfi (chiziq bilan). Ma’lumot onlayn kompyuterlardan `freeze.get` bilan olinadi: varaq ochilganda, “Yangilash” tugmasi bosilganda va varaq ochiq turganda har 30 soniyada.
2. Harakatlar (tanlangan kompyuterlar yoki butun xona): “Muzlatish” (darhol qayta yuklash belgisi bilan); “Eritish” (yuklashlar soni 1–10 yoki “doimiy”, darhol qayta yuklash belgisi); “Qayta yuklash”. Har biri oqibatini tushuntiradigan tasdiq oynasi bilan. `audit`ga `freeze_set` yoziladi.
3. Birinchi muzlatishdan oldin tekshiruv ro’yxati ko’rsatiladi (`freeze.checklist.*` kalitlari), har band belgilanmaguncha tugma o’chiq: Windows yangilangan; kerakli dasturlar o’rnatilgan; `Student` akkaunti parolli; BIOS parol bilan yopilgan; bitta kompyuterda sinab ko’rilgan.
4. “Internet qoidalari” varag’idagi siyosat tahrirchisiga “Muzlatish” bo’limi qo’shiladi: `freeze.overlay_type`, `freeze.overlay_mb`, `freeze.warn_pct`, `freeze.crit_pct`, `freeze.maintenance`. Varaq nomi “Xona siyosati”ga o’zgartiriladi.
5. Xona sahifasidagi kartochkada muzlatilgan kompyuter belgisi (`status.freeze.current`) va `overlay` hodisasi kelganda ogohlantirish belgisi ko’rinadi.
6. Jadvalga “Bo’sh joy” ustuni qo’shiladi (`disk_free_mb`, GB ko’rinishida; 5 GB dan kam bo’lsa qizil). `overlay` hodisasi `level` = `disk_low` bilan kelsa, kartochkada `pc.disk_low` belgisi ko’rinadi. Varaq tepasida doimiy eslatma turadi (`freeze.update_hint`): muzlatilgan kompyuterlarda Windows va brauzerlar yangilanmaydi; Windows yangilanishlari xizmat oynasida o’rnatiladi (3.8); brauzer va boshqa dasturlarni yangilash uchun xona oyiga bir marta “doimiy” eritiladi va yangilanishlar tugagach qayta muzlatiladi; sanoqli eritishning oxirgi yuklashida avtomatik yangilanishlar o’chiq turadi (3.5 ning 6-pointi). Shu eslatma “Eritish” tasdiq oynasida ham ko’rsatiladi.
7. Buyruqlar: `freeze_status`, `freeze_set`.
8. Testlar: jadval holatlari; tekshiruv ro’yxati tugmani ochishi; `freeze_set` soxta agent bilan.

**Tekshiruv.**

- Ikkala VM varaqdan muzlatiladi va eritiladi; jadval haqiqiy holatni ko’rsatadi.

### Stage 3.8 — Xizmat oynasi

**Maqsad:** muzlatilgan kompyuterlar haftada bir marta Windows yangilanishlarini o’zi o’rnatadi. Bu Stage faqat `servicing_ok` = `yes` bo’lsa bajariladi; aks holda o’tkazib yuboriladi va bu `docs/DECISIONS.md`ga yoziladi.

1. Launcher’ga `maintenance` buyrug’i qo’shiladi: `tmp\maintenance.request` nomli bo’sh fayl yaratadi va tugaydi.
2. `ensure_state()`ga qadam: `freeze.maintenance.enabled` `true` bo’lsa `LinorMaintenance` vazifasi mavjud bo’ladi: `schtasks /Create /TN LinorMaintenance /SC WEEKLY /D <MON..SUN> /ST <HH>:00 /RU SYSTEM /TR "\"<INSTALL_DIR>\linor-launcher.exe\" maintenance" /F`. `false` bo’lsa vazifa o’chiriladi.
3. Agent har 30 soniyada so’rov faylini tekshiradi. Fayl bo’lsa o’chiriladi va shartlar tekshiriladi: holat `frozen`; dars faol emas; `counters.json`dagi `maint_state` `idle`. Bittasi bajarilmasa, sababi logga yoziladi va hech narsa qilinmaydi.
4. Boshlash: `maint_state` = `servicing` va `maint_started_ms` yoziladi; UI’ga `notice` (`code` = `maintenance_soon`); `servicing_enable()`; `shutdown.exe /r /t 60`.
5. `UwfStatus.servicing` `true` bo’lgan sessiyada agent helper va UI’ni ishga tushirmaydi va `lesson.claim`ga `busy` qaytaradi (`owner_name` = `maintenance`). Shu sessiyada muzlatish profilining ikki registry qiymati olib tashlanadi (3.5 ning 6-pointi), shunda Windows Update to’siqsiz ishlaydi.
6. Tugash: holat yana `frozen`, `servicing` `false` va `maint_state` `servicing` bo’lsa: `maint_state` = `idle`, `freeze` hodisasi `mode` = `maintenance_done` bilan yoziladi. Shu yuklashda `ensure_state()` muzlatish profilining ikki registry qiymatini qayta yozadi va diskka saqlaydi (3.5 ning 6-pointi), shuning uchun keyingi yuklashlarda ular agent ishga tushishidan oldin kuchda turadi. `maint_started_ms`dan 6 soat o’tib ham tugamagan bo’lsa, logga xato yoziladi.
7. Testlar: shartlarni tekshiradigan sof funksiya; holat o’tishlari soxta `Uwf` bilan.

**Tekshiruv.**

- `linor-launcher.exe maintenance` qo’lda bajarilgach, VM xizmat rejimiga o’tadi va o’zi muzlatilgan holatga qaytadi; logda `maintenance_done` bor.
- Xizmat oynasidan keyingi birinchi yuklashda logdagi `frozen_profile` yozuvida `changed` = `true` va `committed` = `true`; yana bir qayta yuklashdan keyin `changed` = `false`. Ikkala yuklashda ham `reg query "HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsUpdate\AU" /v NoAutoUpdate` 1 ni ko’rsatadi. `registry_commit_ok` = `no` bo’lsa bu band tekshirilmaydi.

### Stage 3.9 — Phase 3 dars sinovi

**Maqsad:** yangilash va muzlatish kundalik ishda xavfsiz ekanini tasdiqlash.

1. `cargo xtask set-version 0.3.0`; VM’larda o’rnatuvchi oxirgi marta qo’lda ishga tushiriladi. Bundan keyingi har versiya `.lnrpkg` bilan tarqatiladi.
2. Quyidagi jadvaldagi sinovlar bajariladi, natijalar `docs/TESTLOG.md`ga yoziladi.
3. Haqiqiy sinfda kamida 3 ta kompyuter bir hafta muzlatilgan holda ishlatiladi; har kuni overlay sarfi va shikoyatlar yoziladi.
4. `v0.3.0` tegi, `p3-ok` snapshot.

| Sinov | Kutilgan natija |
| --- | --- |
| `0.3.1` sinov paketi butun xonaga | 2 daqiqa ichida hamma yangi versiyada |
| Buzilgan agentli paket | 1 daqiqa ichida eski versiyaga qaytadi |
| Yangilanish paytida kompyuter o’chiriladi | keyingi yuklashda agent ishlaydi (eski yoki yangi versiyada) |
| Muzlatilgan kompyuterda yangilanish | qayta yuklashdan keyin ham yangi versiya |
| UWF yoqiq holda 20 marta qayta yuklash | “Automatic Repair” ekrani chiqmaydi |
| O’quvchi ish stoliga fayl saqlaydi | qayta yuklashda yo’qoladi; ogohlantirish xabari ko’ringan |
| O’quvchi saqlanadigan papkaga saqlaydi | fayl qoladi |
| Muzlatilgan holatda log va siyosat | qayta yuklashdan keyin joyida |
| Yuklash vaqti | muzlatishdan oldingi vaqtdan 20% dan ko’p uzaymaydi |
| Muzlatilgan kompyuterda `uninstall` | 6 kod bilan rad etiladi |
| Qaytarilgan (nosoz) paket, avtomatik tarqatish yoqiq | kompyuterga qayta yuborilmaydi; avtomatik tarqatish o’chadi va ilovada ogohlantirish chiqadi |
| Muzlatilgan kompyuter “o’chirish” orqali o’chirib yoqiladi | asl holatga qaytadi (tez ishga tushirish o’chirilgan) |
| Muzlatilgan xona bir hafta ishlatiladi | Windows va brauzer yangilanishlari qayta-qayta yuklab olinmaydi |

## Phase 4 — Screen asosi

Bu Phase oxirida o’qituvchi dars davomida hamma o’quvchi ekranlarining kichik tasvirini ko’radi, bitta ekranni kattalashtirib kuzatadi va o’z ekranini LAN orqali butun xonaga ko’rsatadi.

**Natija:** versiya `0.4.0`, `.lnrpkg` bilan tarqatiladi. **Kirish sharti:** Phase 3 dars sinovi o’tgan. **Usul:** ekran GDI bilan olinadi va E.6 dagi plitkali JPEG oqimi bilan uzatiladi; video kodek yo’q.

### Stage 4.1 — Helper’da ekran olish

**Maqsad:** helper so’rov bo’yicha asosiy monitorning kichraytirilgan JPEG tasvirini beradi.

1. `linor-win::capture`: `Capturer::new()` ekran DC’si, xotira DC’si va asosiy monitor o’lchamidagi DIB bo’limini (32 bit, yuqoridan pastga, BGRA) yaratadi. `capture() -> Frame { w, h, bgra }` har chaqiruvda `GetSystemMetrics` bilan o’lchamni tekshiradi; o’zgargan bo’lsa resurslarni qayta yaratadi; keyin `BitBlt` (`SRCCOPY | CAPTUREBLT`). `cursor_pos()` `GetCursorPos` bilan.
2. Helper ishga tushganda `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)` chaqiradi, shunda tasvir haqiqiy piksellarda olinadi.
3. `linor-net::img` moduli (sof kod): `bgra_to_rgb`, `resize_bgra(frame, max_w)` (`fast_image_resize`, bilinear; nisbat saqlanadi, balandlik juft songa yaxlitlanadi; kenglik `max_w`dan kichik bo’lsa o’zgarmaydi), `encode_jpeg(rgb, w, h, quality)` (`image` crate’ining JPEG kodlovchisi).
4. `cap.thumb`: ekran olinadi, kichraytiriladi, JPEG qilinadi; javob `re` (`w`, `h`) va bitta ikkilik freym. Qulf yoqiq paytda ekran olinmaydi: `re` `ok` = `false`, `msg` = `locked`.
5. Helper’ning pipe’ga yozishi bitta yozuvchi vazifa orqali o’tadi (ichki navbat). Navbat elementi yo bitta JSON xabar, yo JSON xabar va unga tegishli ikkilik freymlar to’plami; to’plam bo’linmasdan yoziladi.
6. Agent tomoni: `helper.thumb(max_w, quality)` bir vaqtda bitta so’rov yuboradi, 3 soniya kutadi. Pipe’dan o’qiydigan vazifa xabarlarni turi bo’yicha tarqatadi: `re` kutayotgan so’rovga, `active_window` va `idle` holatga, plitka freymlari faol ko’rish oqimiga (4.4).
7. Testlar: sun’iy kadr (rang o’tishi) kichraytirilib JPEG qilinadi va qayta ochilganda o’lchami kutilganidek; `bgra_to_rgb`; nisbat hisobi (1920x1080 va 1366x768 uchun `max_w` 320).

**Tekshiruv.**

- Helper’ga `dev-tools` nomli cargo xususiyati qo’shiladi; faqat shu xususiyat bilan yig’ilganda `--dump-thumb <fayl>` bayrog’i mavjud bo’ladi: u bitta tasvir olib, 320 piksel kenglikdagi JPEG’ni faylga yozadi va tugaydi. Reliz paketlari bu xususiyatsiz yig’iladi. `Student` sessiyasida ishga tushirilganda fayldagi tasvirda ish stoli aniq ko’rinadi.
- Bitta `cap.thumb` so’rovi sinf kompyuterida 150 ms dan kam vaqt oladi (o’lchov agent logiga yoziladi).

### Stage 4.2 — `screen.thumb` va kichik ekranlar to’ri

**Maqsad:** dars davomida xona sahifasidagi har kartochkada o’quvchi ekranining jonli kichik tasviri.

1. `OPS` jadvaliga Phase 4 qatorlari qo’shiladi; `caps`ga `screen` qo’shiladi.
2. `screen.thumb` oqimi: har `interval_ms`da bitta qadam. Sessiyada foydalanuvchi yoki helper bo’lmasa `nouser`. Aks holda tasvir so’raladi; helper `locked` qaytarsa yoki JPEG baytlarining `xxh3_64` xeshi oxirgi yuborilganiga teng bo’lsa `same`; aks holda `frame` va ikkilik freym.
3. Oqim uch holda tugaydi: mijoz yopadi; dars tugaydi (`end_lesson`ga qadam qo’shiladi: barcha ekran oqimlari yopiladi); yozishda xato. Bitta ulanishda bitta `screen.thumb`: yangisi eskisini almashtiradi.
4. Tray holati: agentda kamida bitta `screen.thumb` oqimi ochiq turgan butun vaqt davomida tray holati `viewing` bo’ladi; oxirgi oqim yopilganda, dars davom etayotgan bo’lsa, `lesson`ga qaytadi. Shunda o’quvchi ekrani o’qituvchiga ko’rinayotgan har lahzada belgi to’q sariq turadi (A.5 ning 6-bandi).
5. O’qituvchi ilovasi: `DesiredState`ga `thumbs: bool` qo’shiladi (dars boshlanganda `true`). `resync` har ulangan kompyuterda oqim ochadi: `interval_ms` = `THUMB_DEFAULT_INTERVAL_MS`, `max_w` = 320, `quality` = 60. Xonada 20 tadan ko’p kompyuter bo’lsa `interval_ms` = 2000.
6. Backend har kompyuterning oxirgi JPEG’ini xotirada saqlaydi va frontend’ga `tauri::ipc::Channel` orqali yuboradi: xabar = 32 bayt `agent_pk` va JPEG baytlari. `channel_mode` = `base64` bo’lsa, `{ agent_pk, jpeg_b64 }` JSON’i yuboriladi.
7. Frontend har tasvir uchun `Blob` va `URL.createObjectURL` yaratadi, eskisini `URL.revokeObjectURL` bilan bo’shatadi va kartochkadagi `<img>`ga qo’yadi.
8. Kartochka o’lchami uch bosqichli tanlov bilan o’zgaradi (kengligi 160, 240, 320 piksel). 10 soniya davomida na `frame`, na `same` kelmagan kartochka xiralashtiriladi. Qulflangan kompyuter tasviri ustida qulf belgisi turadi.
9. Asboblar panelida “Ekranlar” tugmasi `thumbs`ni yoqadi va o’chiradi.
10. Tasvirlar diskka yozilmaydi; skrinshotni saqlash funksiyasi yo’q.
11. Testlar: agent oqimi soxta helper bilan (`frame`, `same`, `nouser`, `locked` ketma-ketligi); dars tugaganda oqim yopilishi; dars egasi bo’lmagan chaqiruvchi `not_owner` oladi.

**Tekshiruv.**

- Dars boshlangach ikkala VM’ning ekrani kartochkalarda ko’rinadi va o’zgarish 2 soniya ichida aks etadi.
- Dars tugagach tasvirlar yangilanmay qoladi.
- Dars yo’q paytda `dev call ... --op screen.thumb` `not_owner` qaytaradi.

### Stage 4.3 — Plitka kodeki va `TileCanvas`

**Maqsad:** E.6 oqimini yaratadigan, yozadigan, o’qiydigan va chizadigan umumiy kod.

1. `linor-net::tiles`, `TileGrid { w, h, cols, rows }`: `tile_rect(tx, ty)` chekka plitkalarning kichikroq o’lchamini hisobga oladi.
2. `TileStore`: `update(frame, quality)` har plitkaning BGRA baytlaridan `xxh3_64` xesh hisoblaydi; xeshi o’zgargan plitka JPEG qilinadi va `{ version, jpeg }` bo’lib saqlanadi. `version` har `update`da 1 ga oshadigan umumiy hisoblagich. Kadr o’lchami o’zgarsa hamma plitka qayta kodlanadi. Kursor koordinatasi alohida saqlanadi.
3. `TileSender` (har qabul qiluvchiga bittadan): har plitka uchun oxirgi yuborilgan `version`ni eslab qoladi. `next_frame(&store)` `version`i kattaroq plitkalarni qaytaradi; hech biri o’zgarmagan bo’lsa hech narsa qaytarmaydi. To’liq kadr E.6 ning 5-bandidagi to’rt holatda beriladi. `seq` har qaytarilgan kadrda 1 ga oshadi.
4. Bu tuzilma sekin qabul qiluvchini to’g’ri qo’llaydi: u oraliq versiyalarni o’tkazib yuboradi, lekin har doim eng yangi holatga keladi. Navbat va kadr tashlash mantig’i yozilmaydi.
5. `write_tile_frame(writer, frame)` va `read_tile_frame(reader)` E.6 ning 2 va 3-bandlari bo’yicha.
6. `pack_for_ui(frame) -> Vec<u8>`: bitta bufer: 4 bayt sarlavha uzunligi (u32, big-endian), sarlavha JSON’i, keyin har plitka uchun 2 bayt `tx`, 2 bayt `ty`, 4 bayt uzunlik va JPEG baytlari.
7. `packages/ui-kit`da `TileCanvas` komponenti: `pack_for_ui` buferlarini qabul qiladi. Kadrlar navbat bilan, bittalab qayta ishlanadi: bufer tahlil qilinadi; har plitka `createImageBitmap(new Blob([bayt], { type: "image/jpeg" }))` bilan ochiladi; kadrning hamma plitkasi tayyor bo’lgach `canvas`ga chiziladi. Kanvas kadr o’lchamida, CSS bilan konteynerga nisbat saqlangan holda sig’diriladi.
8. `TileCanvas` E.6 ning 6-bandini bajaradi: birinchi to’liq kadrgacha chizmaydi; `seq` uzilsa chizishni to’xtatadi va `onNeedRefresh` chaqiradi.
9. Kursor kanvasga chizilmaydi: kanvas ustida alohida kichik doira elementi `cx`, `cy` bo’yicha joylashtiriladi; koordinata -1 bo’lsa yashiriladi.
10. `channel_mode` = `base64` bo’lsa, bufer base64 satr bo’lib uzatiladi va frontend uni baytga aylantiradi; qolgani o’zgarmaydi.
11. Rust testlari: o’zgarmagan kadr hech narsa bermaydi; bitta piksel o’zgarsa aynan bitta plitka chiqadi; ikki qabul qiluvchi (biri har 5-yangilanishni oladi) oxirida bir xil tasvirga keladi (plitkalar ochilib yig’ilgan tasvirning manbadan o’rtacha farqi 6 dan kam); o’lcham o’zgarsa to’liq kadr; `FULL_FRAME_EVERY_MS`dan keyin to’liq kadr; yozish va o’qish aylanishi.
12. TypeScript testlari: bufer tahlilchisi; `seq` uzilishi mantig’i.

**Tekshiruv.**

- `cargo test -p linor-net tiles` o’tadi.
- `pnpm --filter @linor/ui-kit test` o’tadi.

### Stage 4.4 — `screen.view`: bitta ekranni kuzatish

**Maqsad:** o’qituvchi tanlangan o’quvchi ekranini alohida oynada, katta o’lchamda ko’radi.

1. Helper, `cap.view.start`: alohida oqimda sikl ishlaydi: ekran olinadi; kengligi `max_w`dan katta bo’lsa kichraytiriladi; `TileStore.update`; `TileSender.next_frame`; kadr bo’lsa pipe’ga yoziladi. Sikl tezligi `fps`, lekin `docs/DECISIONS.md`dagi `screen_view_max_fps`dan oshmaydi. `cap.view.refresh` keyingi kadrni to’liq qiladi; `cap.view.stop` siklni to’xtatadi. Qulf yoqiq paytda kadr yuborilmaydi.
2. Agent, `screen.view`: boshqa ko’rish faol bo’lsa `busy`. Helper’ga `cap.view.start` yuboriladi va javob qaytariladi. Keyin ikki vazifa: birinchisi helper’dan kelgan plitka kadrlarini QUIC oqimiga yozadi (har kadr yozib bo’linmaguncha keyingisi o’qilmaydi); ikkinchisi mijozdan `{"cmd":"refresh"}` freymini kutadi va `cap.view.refresh` yuboradi.
3. Ko’rish to’rt holda tugaydi va har birida helper’ga `cap.view.stop` yuboriladi: mijoz oqimni yopadi; dars tugaydi; bitta kadrni yozish 5 soniyadan oshadi; helper uziladi.
4. Ko’rish faol paytda tray holati `viewing`. Ko’rish tugagach, ochiq `screen.thumb` oqimi ham qolmagan bo’lsa, holat `lesson`ga qaytadi.
5. O’qituvchi ilovasi: kartochkaga ikki marta bosish `view-<agent_pk>` nomli yangi oyna ochadi (1100x700) va unda `TileCanvas` turadi. Backend `view_open(agent_pk, preset)` `screen.view` oqimini ochadi va kadrlarni `pack_for_ui` bilan shu oynaga uzatadi. Oyna yopilganda `view_close` oqimni yopadi.
6. Ikki tayyor sozlama: “Tez” (`max_w` 960, `fps` 5, `quality` 50) va “Aniq” (`max_w` 1920, `fps` 5, `quality` 75). Oyna asboblari: sozlamani almashtirish (oqim qayta ochiladi), yangilash (`refresh`), qulflash yoki ochish, xabar yuborish.
7. Bir vaqtda ko’pi bilan 4 ta ko’rish oynasi; beshinchisi `view.limit` matni bilan rad etiladi.
8. Testlar: agent handler’i soxta helper bilan (kadrlar o’tadi, `refresh` yetib boradi, dars tugaganda to’xtaydi, ikkinchi ko’rish `busy`).

**Tekshiruv.**

- VM ekrani ko’rish oynasida ochiladi; sichqoncha harakati va matn terish 0.5 soniya ichida ko’rinadi.
- Kichik ekranlar yoki ko’rish oynasi ochiq paytda o’quvchi tray belgisi to’q sariq; o’qituvchi “Ekranlar”ni o’chirib, ko’rish oynasini yopgach yashil.
- VM ekran o’lchami o’zgartirilsa, tasvir buzilmay yangi o’lchamga o’tadi.

### Stage 4.5 — Namoyish: o’qituvchi ekrani o’quvchilarda

**Maqsad:** o’qituvchi ekrani LAN orqali xonaning hamma kompyuterida 1 soniyadan kam kechikish bilan ko’rinadi.

1. O’qituvchi backend’i: `Capturer` alohida oqimda sekundiga 5 marta asosiy monitorni oladi; kengligi 1920 dan katta bo’lsa kichraytiradi; bitta umumiy `TileStore`ni yangilaydi (`quality` 70) va `tokio::sync::watch` orqali xabar beradi. Kodlash bir marta bajariladi, natija hamma qabul qiluvchiga beriladi.
2. Har maqsad kompyuter uchun alohida vazifa va alohida `TileSender`: xabar kelganda `next_frame` oladi va o’sha kompyuterning `demo.frames` oqimiga yozadi. Bitta kompyuter sekin bo’lsa, boshqalari kutmaydi.
3. Tezlik budjeti. Namoyishning umumiy chiquvchi tezligi chegaralanadi; aks holda ekranda video o’ynaganda 30 ta kompyuterga yuborilgan oqimlar tarmoqni to’ldirib qo’yadi. `linor-win::net::ipv4_interfaces()` har interfeys uchun ulanish tezligini (`link_mbps`) va simsiz ekanini (`wireless`) ham qaytaradi. Hisobga olinadigan interfeys: xonadagi birinchi onlayn kompyuterning `last_ip` manzili bilan bir tarmoqda turgani; bunday interfeys bo’lmasa, faol interfeyslarning eng sekini. Budjet: sozlamadagi “Namoyish tezligi chegarasi” (standart: simli interfeysda 40 Mbit/s, simsizda 15 Mbit/s) va shu interfeys `link_mbps`ining 40 foizidan kichigi. Backend har soniyada barcha maqsadlarga yozilgan baytlarni jamlaydi. Besh daraja bor (`fps`, `quality`, eng katta kenglik): 0 (5, 70, 1920), 1 (4, 60, 1920), 2 (3, 50, 1600), 3 (2, 45, 1280), 4 (1, 40, 1280). Tezlik 2 soniya ketma-ket budjetdan oshsa daraja 1 ga oshadi; 10 soniya budjetning yarmidan past tursa 1 ga kamayadi. 4-darajada ham budjetdan oshsa, keyingi kadr budjet imkon berguncha kechiktiriladi (oraliq holatlar tashlab ketiladi, `TileSender` har doim oxirgi holatni yuboradi). Cheklov davomiy yuklamaga qaratilgan: bitta kadr ichida tezlik cheklanmaydi, ya’ni slayd almashganda to’liq kadr darhol yuboriladi. Joriy daraja va tezlik `demo.running` belgisi yonida ko’rsatiladi. Namoyish matn va slaydlar uchun mo’ljallangan; video ko’rsatilganda sifat va kadrlar soni shu qoida bo’yicha pasayadi.
4. Agent, `demo.start`: qulf yoqiq bo’lsa `conflict`. UI’ga `demo.start` yuboriladi; `mode` = `full` bo’lsa `KF_FOCUS` kalitlari yoqiladi. `demo.frames`: kelgan har kadr UI pipe’iga bo’linmasdan yoziladi. `demo.stop`: UI’ga `demo.stop`, `KF_FOCUS` kalitlari o’chiriladi. `end_lesson`ga qadam: faol namoyish to’xtatiladi.
5. Agent namoyish davomida har plitkaning oxirgi JPEG’ini va kadr o’lchamini xotirada saqlaydi (`DemoCache`). UI qayta ulanganda (1.6 dagi `resend_ui_state()`), namoyish faol bo’lsa, agent `demo.start` va shu keshdan yig’ilgan to’liq kadrni yuboradi; `mode` = `full` bo’lsa `KF_FOCUS` kalitlari yoqiqligicha qoladi.
6. O’quvchi UI, `demo` oynasi. `mode` = `full`: asosiy monitorni to’liq qoplaydi, doim ustda, bezaksiz, vazifalar panelida ko’rinmaydi, yopish so’rovi e’tiborga olinmaydi. `mode` = `window`: 960x540 o’lchamli oddiy oyna; yopilsa yashirinadi va tray menyusidagi `tray.demo` bandi bilan qayta ochiladi.
7. Oynada `TileCanvas` turadi. `demo.stop` kelganda, pipe uzilganda yoki 30 soniya kadr kelmaganda oyna yopiladi (har 10 soniyada keladigan to’liq kadr tiriklik belgisi vazifasini bajaradi).
8. O’qituvchi ilovasi: “Ekranni ko’rsatish” tugmasi oyna ochadi: maqsad (hamma yoki tanlanganlar) va rejim (to’liq ekran yoki oynada). Boshlashdan oldin ilova `locked` holatini `false` qiladi va hammaga `lock.set` yuboradi. Namoyish paytida sahifa tepasida `demo.running` belgisi va “To’xtatish” tugmasi turadi.
9. `DesiredState`ga `demo: Option<{ demo_id, mode, targets }>` qo’shiladi. Kech ulangan kompyuter `resync`da `demo.start` va `demo.frames` oladi; uning `TileSender`i birinchi kadrni to’liq yuboradi.
10. Buyruqlar: `demo_start(targets, mode)`, `demo_stop()`.
11. Testlar: uchta soxta qabul qiluvchi (biri sekin) bilan tarqatish, hammasi oxirgi holatga keladi; agentdagi namoyish holat mashinasi soxta UI bilan; qulf paytida `conflict`.

**Tekshiruv.**

- To’liq ekran rejimida ikkala VM o’qituvchi ekranini ko’rsatadi; o’quvchi `Alt+Tab` va `Win` bilan chiqa olmaydi.
- Oyna rejimida o’quvchi oynani kichraytirib o’z ishini davom ettira oladi.
- Namoyish paytida o’qituvchi ilovasi yopilsa, 30 soniya ichida o’quvchidagi oyna yopiladi va klaviatura cheklovi olinadi.

### Stage 4.6 — Tezlik va chegaralar

**Maqsad:** ekran funksiyalari sinf kompyuterlarini sekinlashtirmasligini o’lchov bilan tasdiqlash.

1. Moslashuvchan oraliq: agent oxirgi 10 ta `cap.thumb` vaqtining o’rtachasini hisoblaydi; 200 ms dan oshsa oqim oralig’ini ikki baravar qiladi (5000 ms dan oshmaydi), 80 ms dan tushsa so’ralgan qiymatga qaytaradi.
2. O’qituvchi backend’i har oqim bo’yicha sekundiga baytlarni sanaydi; xona sahifasi pastida umumiy tezlik (Mbit/s) ko’rsatiladi.
3. O’lchovlar bajariladi va `docs/TESTLOG.md`ga yoziladi: kichik ekranlar paytida o’quvchi kompyuterida helper va agentning protsessor sarfi; 30 ta kichik ekran bilan o’qituvchi ilovasining protsessor va xotira sarfi; ko’rish va namoyish paytidagi tarmoq tezligi.
4. Chegaralar kodda konstanta bo’lib turadi: agentda bir vaqtda bitta `screen.view`; o’qituvchida 4 ta ko’rish oynasi; darsda bitta namoyish.
5. Ikki monitorli kompyuterda faqat asosiy monitor olinishi va 125% hamda 150% masshtabda tasvir to’liq chiqishi tekshiriladi.

**Tekshiruv.**

- Kichik ekranlar paytida o’quvchi kompyuterida Linor jarayonlarining jami protsessor sarfi 5% dan kam.
- 30 ta kartochka bilan o’qituvchi ilovasi xotirasi 600 MB dan kam va interfeys qotmaydi.

### Stage 4.7 — Phase 4 dars sinovi

**Maqsad:** ekran funksiyalarini haqiqiy sinfda sinash.

1. `cargo xtask set-version 0.4.0`; `cargo xtask package-update`; paket 3.3 dagi oyna orqali tarqatiladi (yangilash mexanizmining birinchi haqiqiy ishlatilishi).
2. Jadvaldagi sinovlar bajariladi, natijalar `docs/TESTLOG.md`ga yoziladi.
3. Haqiqiy sinfda (kamida 12 ta kompyuter) bitta dars: 15 daqiqa namoyish, qolgan vaqt kichik ekranlar bilan kuzatish.
4. `v0.4.0` tegi, `p4-ok` snapshot.

| Sinov | Kutilgan natija |
| --- | --- |
| 12 kompyuterga namoyish, kechikish (ekrandagi soat suratga olinadi) | 1 soniyadan kam |
| 45 daqiqa uzluksiz namoyish | uzilish yo’q, o’qituvchi ilovasi xotirasi o’smaydi |
| O’qituvchi ekranida video, 12 kompyuter | umumiy chiquvchi tezlik budjetdan oshmaydi; daraja o’zi pasayadi; o’quvchilarda sekundiga kamida 1 kadr |
| Budjet qo’lda 10 Mbit/s qilib qo’yiladi (30 kompyuterli sinfga teng yuklama) | namoyish uzilmaydi; slayd almashishi `T` soniya ichida ko’rinadi, bunda `T` = 1 + `tile_full_bytes_slide` × kompyuterlar soni × 8 / 10 000 000 (0.5 dagi o’lchovdan hisoblanadi va `docs/TESTLOG.md`ga yoziladi) |
| Namoyish paytida o’quvchi UI jarayonini o’chiradi | 3 soniya ichida namoyish oynasi to’liq tasvir bilan qaytadi |
| Namoyish paytida o’quvchi kompyuterining protsessor sarfi | 25% dan kam |
| Kichik ekranlarning kechikishi | 2 soniyadan kam |
| Bitta kompyuter tarmoqdan uziladi | qolganlarida namoyish to’xtamaydi |
| Dars yo’q paytda ekran so’rovi | `not_owner` |
| Kichik ekranlar yoki katta ko’rish paytida tray belgisi | to’q sariq; ikkalasi ham yopiq bo’lsa yashil |
| Muzlatilgan kompyuterlarda | hamma ekran funksiyasi ishlaydi |

## Phase 5 — Guard to’liq

Bu Phase oxirida blok sayt ichidagi yo’l darajasida ishlaydi (`youtube.com` ochiq, `youtube.com/shorts` yopiq), o’quvchi bloklangan sahifa o’rniga tushunarli xabar ko’radi, DNS’ni chetlab o’tish yo’llari yopiladi, ruxsat etilmagan dasturlar ishlamaydi va o’qituvchi hisobot oladi.

**Natija:** versiya `0.5.0`. **Kirish sharti:** Phase 4 dars sinovi o’tgan. **Tashqi bog’liqlik:** kengaytma Chrome Web Store va Edge Add-ons’da tasdiqlanishi kerak; ko’rib chiqish bir necha kundan bir necha haftagacha cho’zilishi mumkin, shuning uchun u birinchi Stage’da yuboriladi.

### Stage 5.1 — Kengaytma skeleti va do’konlarga yuborish

**Maqsad:** bo’sh, lekin agent bilan bog’lana oladigan kengaytma do’konlarga erta yuboriladi.

1. `extension/` loyihasi: TypeScript, `esbuild`, pnpm paket nomi `linor-guard`. Manba `extension/src/`da, yig’ilgan natija `extension/dist/`da.
2. `manifest.json` (Manifest V3): `name` `Linor Guard`; `permissions`: `declarativeNetRequest`, `nativeMessaging`, `tabs`, `webNavigation`, `storage`, `alarms`; `host_permissions`: `<all_urls>`; `background.service_worker`: `sw.js`; `web_accessible_resources`: `blocked.html`; `minimum_chrome_version`: `116`.
3. Ikki yig’ish rejimi: `pnpm --filter linor-guard build:dev` manifestga `key` maydonini qo’shadi (ishlab chiqishda kengaytma identifikatori o’zgarmasligi uchun); `build:store` qo’shmaydi. `pnpm --filter linor-guard zip` `dist/extension/linor-guard-<versiya>.zip` yaratadi.
4. Service worker ishga tushganda `chrome.runtime.connectNative("uz.linor.guard")` bilan ulanadi va `{ "t": "hello", "ext_ver": "<versiya>" }` yuboradi. Uzilsa 1, 2, 5, 10, 30 soniya kutib qayta ulanadi; `chrome.alarms` har daqiqada ulanishni tekshiradi.
5. `docs/extension-privacy.md` yoziladi: kengaytma qaysi ma’lumotni (ochilgan sahifa manzili va sarlavhasi) qayerga (faqat shu kompyuterdagi Linor agentiga) yuborishi.
6. Odam: Chrome Web Store’da ishlab chiquvchi akkauntini ochadi (bir martalik to’lov), Edge Add-ons’da akkaunt ochadi, maxfiylik matnini ochiq manzilga joylaydi va `build:store` paketini ikkala do’konga ro’yxatda ko’rinmaydigan (unlisted) qilib yuboradi.
7. Do’konlar bergan identifikatorlar va ishlab chiqish identifikatori `consts.rs`ga yoziladi: `EXT_ID_CHROME`, `EXT_ID_EDGE`, `EXT_ID_DEV`.
8. Testlar: `vitest` va `chrome` API’sining soxta nusxasi bilan qayta ulanish mantig’i.

**Tekshiruv.**

- `build:dev` natijasi VM’dagi Chrome’ga “Load unpacked” bilan yuklanadi va xatosiz ishga tushadi.
- Ikkala do’konda paket “ko’rib chiqilmoqda” holatida.

### Stage 5.2 — Native messaging host va agent bilan aloqa

**Maqsad:** kengaytma agentdan qaror so’raydi va unga sahifa hisobotini yuboradi.

1. Crate `apps/student/nmh` (`linor-nmh`): sinxron dastur; bog’liqliklari faqat `serde_json` va `linor-win` (pipe serverini tekshirish uchun). `package-student` va `package-update` endi bu faylni ham qo’shadi (F.8 ning 8-sharti).
2. Brauzer tomoni: stdin va stdout orqali, har xabar 4 bayt uzunlik (u32, **little-endian**) va UTF-8 JSON. Agent tomoni: `\\.\pipe\linor-nmh`, E.3 freymingi (big-endian). Dastur ikki yo’nalishda xabarlarni o’zgarishsiz uzatadi.
3. `browser` qiymati ota jarayon fayli nomidan aniqlanadi: `msedge.exe` bo’lsa `edge`, aks holda `chrome`. Kengaytmaning `hello` xabariga shu maydon qo’shilib agentga uzatiladi.
4. `linor-nmh.exe` pipe’ning to’liq nomini o’z papkasidagi `nmh-pipe.txt` faylidan o’qiydi (B.3) va ulangach `server_session_id` 0 ekanini tekshiradi. Fayl yo’q bo’lsa, pipe’ga ulanib bo’lmasa yoki tekshiruv o’tmasa, brauzerga `{ "t": "error", "code": "agent_down" }` yuboriladi va dastur tugaydi. stdin yopilsa ham dastur tugaydi.
5. Agent `linor-nmh` pipe’ini tasodifiy qo’shimchali nom va B.3 dagi SDDL bilan ochadi va har ishga tushganda to’liq nomni `bin\<versiya>\nmh-pipe.txt` fayliga yozadi. Bir vaqtda 8 tagacha mijoz; mijozning fayl yo’li `bin\<versiya>\linor-nmh.exe`ga teng bo’lishi shart. Bu pipe mijozlarini brauzer ishga tushiradi, shuning uchun PID tekshiruvi qo’llanmaydi; undan kelgan har xabar ishonchsiz ma’lumot deb qaraladi.
6. `ensure_state()`ga qadam: `bin\<versiya>\uz.linor.guard.json` manifest fayli yoziladi (`name`, `description`, `path`, `type` = `stdio`, `allowed_origins` = uchta identifikator `chrome-extension://<id>/` shaklida). Registry: `HKLM\SOFTWARE\Google\Chrome\NativeMessagingHosts\uz.linor.guard` va `HKLM\SOFTWARE\Microsoft\Edge\NativeMessagingHosts\uz.linor.guard` kalitlarining standart qiymati shu fayl yo’li.
7. `linor-core::policy::effective_path_rules(base, layer)`: `guard.hard`dagi yo’l qoidalari har doim; `guard.block`dagi yo’l qoidalari, agar domeni `L.allow`dagi qoidaga mos kelmasa yoki `lesson.may_allow` `none` bo’lsa; `L.block`dagi yo’l qoidalari har doim.
8. Agent har mijozga `hello`dan keyin va dvigatel har almashganda `rules` yuboradi: `version` (har almashishda 1 ga oshadi), `mode` (kuchdagi rejim), `block` (7-pointdagi ro’yxat), `allow` (bo’sh ro’yxat, kelajak uchun), `lang`.
9. `check` so’roviga javob: avval `decide(host)`; `Allow` bo’lsa, 7-pointdagi ro’yxat F.3 ning 3-bandi bo’yicha tekshiriladi, mos kelsa `block` va sabab `path`. Javob: `re` (`ok` = `true`, `action` = `allow` yoki `block`, `reason`).
10. `page` xabari: `logs.sites` `true` bo’lsa F.5 bo’yicha `page` hodisasi yoziladi; bitta `tab_id`, `host` va `path` uchligi 30 soniyada bir martadan ko’p yozilmaydi. `request_access`: `events.sub`ga `access_request` yuboriladi; bitta host uchun 60 soniyada bir marta.
11. Testlar: `linor-nmh`ning ikki freyming orasidagi o’girishi (xotiradagi oqimlar bilan); `effective_path_rules` (kamida 8 ta holat); `check` javoblari; `page` takrorini kesish.

**Tekshiruv.**

- Kengaytma yuklangan Chrome ochilganda agent logida `nmh hello browser=chrome` qatori paydo bo’ladi; Edge uchun `edge`.
- `Student` nomidan qo’lda ishga tushirilgan boshqa dastur `linor-nmh` pipe’iga ulana olmaydi.

### Stage 5.3 — Kengaytmada blok va hisobot

**Maqsad:** bloklangan manzil o’rniga blok sahifasi chiqadi; yo’l qoidalari sahifa ichidagi o’tishlarda ham ishlaydi.

1. Service worker modullari: `native.ts` (port; `rid` bilan so’rov, 2 soniya kutish), `rules.ts`, `nav.ts`, `report.ts`. Blok sahifasi: `blocked.html`, `blocked.ts`.
2. `rules` kelganda: `version` va `lang` `chrome.storage.session`ga yoziladi; qarorlar keshi tozalanadi; `declarativeNetRequest`ning hamma dinamik qoidasi o’chiriladi va `block`dagi har yo’l qoidasi uchun yangisi qo’shiladi.
3. Dinamik qoida shakli: `regexFilter` = `^https?://([a-z0-9-]+\.)*<domen>/<yo'l>(/|\?|#|$)` (domen va yo’ldagi maxsus belgilar ekranlanadi), `isUrlFilterCaseSensitive` = `false`, `resourceTypes` = `main_frame` va `sub_frame`, harakat: `blocked.html?h=<host>&r=path` ga yo’naltirish.
4. Navigatsiyani tekshirish: `webNavigation.onBeforeNavigate` va `webNavigation.onHistoryStateUpdated` (ikkalasida `frameId` 0), hamda `tabs.onUpdated` (`changeInfo.url` bor bo’lsa). Sxema `http` yoki `https` bo’lmasa hech narsa qilinmaydi. Aks holda `check` yuboriladi; javob `block` bo’lsa `chrome.tabs.update` bilan sahifa `blocked.html?h=<host>&r=<reason>`ga almashtiriladi.
5. Kesh: `allow` javobi host bo’yicha 30 soniya saqlanadi (yo’l qoidalari keshga qaramay har safar mahalliy tekshiriladi). Port uzilgan bo’lsa yoki javob 2 soniyada kelmasa, sahifa ochiq qoladi: DNS bloki baribir ishlaydi.
6. Blok sahifasi: sarlavha, host, sabab matni va “Ruxsat so’rash” tugmasi. Matnlar kengaytma ichidagi `locales/<til>.json` nusxasidan (`blocked.*` kalitlari), til `rules.lang`dan. Sabab `hard` bilan boshlansa tugma ko’rsatilmaydi. Tugma `request_access` yuboradi va `blocked.requested` matniga almashadi.
7. Hisobot: asosiy freym navigatsiyasi tugaganda va faol varaq almashganda `page` yuboriladi: `host`, `path` (so’rov qismisiz), `title` (120 belgigacha), `tab_id`, `ts_ms`, `active`.
8. Testlar: qoidadan `regexFilter` yasash (`youtube.com/shorts` `/shorts`, `/shorts/abc`, `/shorts?x=1` ga mos, `/shortsabc`ga mos emas); `version` almashganda kesh tozalanishi; navigatsiya qarorlari; port uzilgan holat.

**Tekshiruv** (siyosatda `youtube.com/shorts` blokda).

- `youtube.com` ochiladi; Shorts bo’limiga sayt ichidan o’tilganda ham, manzil to’g’ridan-to’g’ri yozilganda ham blok sahifasi chiqadi.
- Domen bo’yicha bloklangan sayt o’rnida brauzer xatosi emas, blok sahifasi chiqadi.
- “Ruxsat so’rash” bosilgach agent logida `access_request` bor.

### Stage 5.4 — Kategoriya ro’yxatlari

**Maqsad:** yuz minglab domenli tayyor ro’yxatlar (masalan kattalar uchun saytlar) bitta sozlama bilan bloklanadi.

1. `linor-core::lists`: `parse_domain_list(text)` 2.7 ning 4-pointidagi uch formatni tushunadi (tahlilchi o’qituvchi ilovasidan shu yerga ko’chiriladi). `build_fst(domains) -> Vec<u8>` domenlarni tartiblaydi, takrorlarni olib tashlaydi va `fst::Set` quradi. `CategoryList::from_bytes`, `len()`, `contains_host(host)`: hostning har qo’shimchasi label chegarasi bo’yicha to’plamdan qidiriladi.
2. `cargo xtask build-lists --in <txt> --out <fst>`.
3. Ichki ro’yxatlar `lists/builtin/`da: `ai.txt` (sun’iy intellekt suhbat va generatsiya xizmatlari), `games.txt` (brauzer o’yin portallari), `doh.txt` (ochiq DoH serverlarining host nomlari). Model har biriga kamida 30 ta taniqli domen yozadi; odam ro’yxatlarni ko’rib chiqadi va tuzatadi. Ular o’qituvchi ilovasiga `.fst` holida qo’shib yig’iladi.
4. Agent, `lists.put`: `name` F.1 dagi kategoriya nomi qoidasiga mos; `size` 64 MiB dan oshmaydi; qabul qilingan baytlarning xeshi `sha256`ga teng; baytlar `fst::Set` sifatida ochiladi va elementlar soni `count`ga teng. Keyin `state\lists\<name>.fst` atomik yoziladi va dvigatel qayta quriladi.
5. Dvigatel: `guard.categories`da darajasi `off` bo’lmagan har nom uchun fayl yuklanadi. Fayl yo’q bo’lsa kategoriya bo’sh hisoblanadi va logga bir marta ogohlantirish yoziladi. F.4 ning 1, 3 va 5-qadamlari endi haqiqiy to’plamlar bilan ishlaydi.
6. O’qituvchi ilovasi, “Xona siyosati” varag’ida “Kategoriyalar” bo’limi: har ro’yxat uchun nom, domenlar soni, daraja (`off`, `block`, `hard`) va “o’qituvchi ocha oladi” belgisi (`lesson.may_open_categories`). Yangi xona qoralamasida `doh` darajasi `hard`.
7. “Ro’yxat import qilish”: admin oldindan yuklab olgan matn faylini tanlaydi va nom beradi; ilova uni tahlil qiladi, `.fst` quradi va `TEACHER_DIR\lists\<name>.fst`ga saqlaydi. Oynada tavsiya etilgan manbalar nomi ko’rsatiladi (`lists.sources_hint` kaliti).
8. Tarqatish: fon vazifasi har 30 soniyada LAN’dagi har `active` kompyuter uchun, uning xonasi siyosatida ishlatilgan har ro’yxatni tekshiradi; kompyuterga yuborilgan oxirgi xesh joriysidan farq qilsa `lists.put` yuboradi. Yuborilgan xeshlar `meta.list_sync` kalitida JSON bo’lib saqlanadi: `{ "<agent_pk>": { "<name>": "<sha256>" } }`.
9. Dars panelida `may_open_categories`dagi har kategoriya uchun tugma: yoqilsa nom `Layer.open_categories`ga qo’shiladi.
10. Testlar: `contains_host` (`sub.example.com` `example.com` yozuviga mos, `notexample.com` mos emas); `lists.put` tekshiruvlari; `decide_cases.json`ga kamida 10 ta kategoriya holati qo’shiladi.

**Tekshiruv.**

- 100000 domenli sinov ro’yxati import qilinadi, `hard` qilib nashr etiladi: ro’yxatdagi domen 2 daqiqa ichida VM’da bloklanadi.
- Katta ro’yxat yuklangach agent xotirasi 30 MB dan ko’p o’smaydi.

### Stage 5.5 — Brauzer siyosatlari

**Maqsad:** o’quvchi brauzerda kengaytmani o’chira olmaydi va DNS’ni chetlab o’tadigan sozlamalarni yoqa olmaydi.

1. `desired_browser_policy(base) -> Vec<RegValue>` sof funksiyasi. Chrome uchun kalit `HKLM\SOFTWARE\Policies\Google\Chrome`, Edge uchun `HKLM\SOFTWARE\Policies\Microsoft\Edge`. Ikkalasida: `DnsOverHttpsMode` = `off` (REG\_SZ); `DeveloperToolsAvailability` = 2, `browser.devtools` `true` bo’lsa 0; `BrowserGuestModeEnabled` = 0; `BrowserAddPersonEnabled` = 0.
2. Inkognito: Chrome’da `IncognitoModeAvailability`, Edge’da `InPrivateModeAvailability`; qiymati 1, `browser.incognito` `true` bo’lsa 0.
3. `browser.force_extension` `true` bo’lsa: `ExtensionInstallForcelist\1` = Chrome’da `<EXT_ID_CHROME>;https://clients2.google.com/service/update2/crx`, Edge’da `<EXT_ID_EDGE>;https://edge.microsoft.com/extensionwebstorebase/v1/crx`; `ExtensionInstallBlocklist\1` = `*`; `ExtensionInstallAllowlist\1` = o’sha brauzerning identifikatori.
4. Proksi: `HKLM\SOFTWARE\Policies\Microsoft\Windows\CurrentVersion\Internet Settings` ichida `ProxySettingsPerUser` = 0 (REG\_DWORD), shunda oddiy foydalanuvchi proksi sozlamasini o’zgartira olmaydi.
5. Firefox uchun `HKLM\SOFTWARE\Policies\Mozilla\Firefox`: `DNSOverHTTPS\Enabled` = 0, `DNSOverHTTPS\Locked` = 1, `DisablePrivateBrowsing` = 1.
6. `ensure_state()`ga qadam: `policy_base.json` mavjud bo’lsa shu qiymatlar yoziladi; farq qilgan yoki yo’q qiymat tuzatiladi. Siyosat o’zgarib biror qiymat kerak bo’lmay qolsa, faqat shu ro’yxatdagi nomlar o’chiriladi. `uninstall` ham ularni o’chiradi.
7. Do’kon hali kengaytmani tasdiqlamagan bo’lsa, xona siyosatida `browser.force_extension` `false` qoldiriladi; bu haqda varaqda ogohlantirish matni turadi.
8. Testlar: `desired_browser_policy` har sozlama kombinatsiyasi uchun; yozish va o’chirish soxta registry bilan.

**Tekshiruv.**

- `chrome://policy` va `edge://policy` sahifalarida yuqoridagi qiymatlar ko’rinadi.
- `Student` kengaytmani o’chira olmaydi, boshqa kengaytma o’rnata olmaydi, inkognito oynasini ocha olmaydi.
- Brauzer sozlamalarida “Secure DNS” o’chirilgan va o’zgartirib bo’lmaydi.

### Stage 5.6 — Dasturlar nazorati va dasturlash rejimi

**Maqsad:** taqiqlangan dasturlar yopiladi, noma’lum joydan ishga tushirilgan fayllar ishlamaydi, dasturlash darsida esa o’quvchi o’zi yozgan dasturni ishga tushira oladi.

1. Avval kichik sinov (`spikes/applocker`, odam bajaradi): `Set-AppLockerPolicy -XmlPolicy <fayl>`dan keyin `C:\LinorData`dagi fayl necha soniyada bloklanishi va ruxsat qo’shilgach necha soniyada ochilishi o’lchanadi; `sc.exe start AppIDSvc` SYSTEM nomidan ishlashi tekshiriladi. Natija kalitlari: `applocker_ok`, `applocker_apply_delay_s`. `applocker_ok` `no` bo’lsa, shu Stage’ning 4–7-pointlari o’tkazib yuboriladi.
2. Jarayon qo’riqchisi (agentda): har 2 soniyada faol sessiyadagi jarayonlar ro’yxati olinadi (`CreateToolhelp32Snapshot`, `ProcessIdToSessionId`). Fayl nomi (kichik harfda) `apps.deny_exe` yoki kuchdagi `L.block_exe` ichida bo’lsa, jarayon `TerminateProcess` bilan yopiladi; `app_block` (`source` = `guard`) yoziladi (bitta nom uchun 30 soniyada bir marta) va UI’ga `notice` (`code` = `app_blocked`) yuboriladi.
3. Himoyalangan nomlar ro’yxati (`consts.rs`, `PROTECTED_EXE`): `linor-` bilan boshlanadigan har nom, `explorer.exe`, `csrss.exe`, `winlogon.exe`, `dwm.exe`, `svchost.exe`, `lsass.exe`, `services.exe`, `smss.exe`, `wininit.exe`, `sihost.exe`, `taskhostw.exe`, `ctfmon.exe`, `fontdrvhost.exe`. Bunday nom `apps.deny_exe` yoki `block_exe`da kelsa, `validate()` hujjatni rad etadi.
4. `linor-core::applocker::build_xml(mode, allow_paths, dev_mode) -> String` ikki to’plamni quradi: `Exe` va `Script` (PowerShell, `.bat`, `.cmd`, `.vbs`, `.js` skriptlari); ikkalasida qoidalar bir xil. Qoidalar: hamma uchun (`S-1-1-0`) ruxsat `%WINDIR%\*`, `%PROGRAMFILES%\*`, `%OSDRIVE%\ProgramData\Linor\Student\bin\*` va har `apps.allow_paths` elementi; administratorlar uchun (`S-1-5-32-544`) ruxsat `*`; `dev_mode` `true` bo’lsa hamma uchun ruxsat `%OSDRIVE%\LinorData\*`. `EnforcementMode`: `audit` uchun `AuditOnly`, `enforce` uchun `Enabled`, `off` uchun `NotConfigured` va qoidasiz.
5. `%WINDIR%\*` qoidasiga istisnolar (`APPLOCKER_WINDIR_EXCEPTIONS`), ya’ni oddiy foydalanuvchi yoza oladigan papkalar: `%WINDIR%\Temp\*`, `%WINDIR%\Tasks\*`, `%WINDIR%\tracing\*`, `%WINDIR%\Registration\CRMLog\*`, `%SYSTEM32%\FxsTmp\*`, `%SYSTEM32%\com\dmp\*`, `%SYSTEM32%\Microsoft\Crypto\RSA\MachineKeys\*`, `%SYSTEM32%\spool\PRINTERS\*`, `%SYSTEM32%\spool\SERVERS\*`, `%SYSTEM32%\spool\drivers\color\*`, `%SYSTEM32%\Tasks\Microsoft\Windows\SyncCenter\*`.
6. Qo’llash: XML `tmp\applocker.xml`ga yoziladi; `Set-AppLockerPolicy -XmlPolicy <fayl>`; `sc.exe start AppIDSvc` (1056 kodi xato emas). Agent ishga tushganda bir marta so’zsiz qo’llanadi; keyin faqat XML o’zgarganda (oxirgi qo’llangan XML xeshi xotirada saqlanadi). Dars qatlamida `dev_mode` `true` va `lesson.may_dev_mode` `true` bo’lsa, XML shu belgi bilan qayta quriladi; qatlam o’chganda asosiy holatga qaytariladi.
7. Xavfsizlik to’ri: rejim `enforce`ga o’tganidan keyin 60 soniya ichida UI jarayoni ketma-ket 3 marta ishga tushmasa, agent o’zi `audit` rejimidagi XML’ni qo’llaydi va logga xato yozadi.
8. AppLocker hodisalari: rejim `off` bo’lmasa har 120 soniyada `Get-WinEvent` bilan `Microsoft-Windows-AppLocker/EXE and DLL` jurnalidan 8003 va 8004 raqamli yangi hodisalar o’qiladi; har biri `app_block` (`source` = `applocker`) bo’lib yoziladi, bitta fayl yo’li uchun 10 daqiqada bir marta.
9. O’qituvchi ilovasi, “Xona siyosati” varag’ida “Dasturlar” bo’limi: AppLocker rejimi (avval bir hafta `audit`, keyin `enforce` degan yo’riqnoma bilan); qo’shimcha ruxsat etilgan papkalar; taqiqlangan dasturlar ro’yxati va ikki tayyor to’plam tugmasi: “Boshqa brauzerlar” (`firefox.exe`, `opera.exe`, `brave.exe`, `vivaldi.exe`, `browser.exe`, `tor.exe`) va “Messenjerlar” (`telegram.exe`, `discord.exe`, `whatsapp.exe`).
10. Qo’shimchalar. Uchinchi tayyor to’plam: “Tizim vositalari” (`taskmgr.exe`, `regedit.exe`, `cmd.exe`, `powershell.exe`, `powershell_ise.exe`, `wt.exe`, `mmc.exe`); yonida eslatma turadi: dasturlash darslarida `cmd.exe` yoki `powershell.exe` kerak bo’lishi mumkin. Skript hodisalari `Microsoft-Windows-AppLocker/MSI and Script` jurnalidan 8006 va 8007 raqamlari bilan o’qiladi va 8-pointdagidek yoziladi (`applocker_ok` `no` bo’lsa bu qism ham o’tkazib yuboriladi). `apps.applocker` `off` bo’lgan xona siyosatida varaq tepasida `apps.applocker_off` ogohlantirishi turadi: bu holatda o’quvchi istalgan ko’chma dasturni ishga tushira oladi. “Dasturlash rejimi” tugmasi yonida eslatma turadi: rejim yoqiq paytda saqlanadigan papkadagi istalgan dastur ishlaydi. Shu to’rt cheklov `docs/SECURITY.md`ga yoziladi (6.4): AppLocker standart holatda o’chiq; skriptlar faqat `Script` to’plami yoqilganda cheklanadi; dasturlash rejimi; saqlanadigan papka muzlatilmagani uchun undagi fayllar qayta yuklashda saqlanib qoladi.
11. Dars panelida: “Dasturni bloklash” (xonadagi kompyuterlarda hozir faol bo’lgan dastur nomlaridan tanlanadi, `Layer.block_exe`ga qo’shiladi) va “Dasturlash rejimi” tugmasi (`Layer.dev_mode`).
12. Testlar: `build_xml` natijasi namuna fayllar bilan solishtiriladi (`off`, `audit`, `enforce`, `dev_mode`); himoyalangan nom rad etilishi; qo’riqchining qaror funksiyasi; hodisalar takrorini kesish.

**Tekshiruv.**

- `telegram.exe` taqiqlanganda u ishga tushgach 3 soniya ichida yopiladi va o’quvchiga xabar chiqadi.
- `enforce` rejimida `Downloads` papkasidagi ko’chma dastur ishlamaydi; `Program Files`dagi dasturlar ishlaydi.
- Dasturlash rejimida saqlanadigan papkadagi kompilyatsiya qilingan dastur ishlaydi; rejim o’chgach ishlamaydi.
- `audit` rejimida hech narsa bloklanmaydi, lekin jurnalda `app_block` qatorlari paydo bo’ladi.

### Stage 5.7 — Firewall bilan qattiqlashtirish

**Maqsad:** brauzerdan tashqari dasturlar ham tashqi DNS serverga to’g’ridan-to’g’ri murojaat qila olmaydi.

1. `ensure_state()`ga qadamlar (`policy_base.json` mavjud bo’lsa). `Linor Block DoT`: chiquvchi, bloklovchi, TCP va UDP, masofaviy port 853.
2. `Linor Block DNS` faqat `fw_dns_trick_ok` = `yes` bo’lsa yaratiladi: Stage 0.7 ning 9-pointidagi ikki qoida (UDP va TCP).
3. Siyosat yo’q bo’lsa yoki `uninstall`da ikkala qoida o’chiriladi.
4. Testlar: kerakli qoidalar ro’yxatini beradigan sof funksiya (siyosat bor, yo’q; bayroq `yes`, `no`).

**Tekshiruv.**

- `Student` nomidan `nslookup example.com 8.8.8.8` javob olmaydi.
- Saytlar odatdagidek ochiladi; Windows tarmoq belgisi “internet bor” holatida.
- Agent logida `upstream_fail_total` o’smaydi.

### Stage 5.8 — Hisobotlar

**Maqsad:** o’qituvchi va admin yig’ilgan loglardan tushunarli xulosa oladi.

1. “Hisobotlar” sahifasi (o’qituvchiga ham ochiq). Filtrlar: xona, sana oralig’i, kompyuter. Sahifaning har ochilishi va filtr o’zgarishi `audit`ga `logs_view` bo’lib yoziladi.
2. Hisobot turlari: eng ko’p kirilgan saytlar (`page` hodisalari, yo’q bo’lsa `dns_ok`); bloklangan urinishlar (host va kompyuter bo’yicha); dasturlarda o’tgan vaqt; dars xulosasi (`lessons` jadvalidagi har dars uchun davomiylik, onlayn kompyuterlar, eng ko’p kirilgan saytlar, bloklar soni); AppLocker `audit` ro’yxati.
3. Saytlar asosiy domen bo’yicha guruhlanadi (`base_domain(host)` sof funksiyasi): odatda oxirgi ikki label; oxirgi label ikki harfli va undan oldingisi `co`, `com`, `net`, `org`, `gov`, `edu`, `ac`dan biri bo’lsa, oxirgi uch label.
4. Dasturda o’tgan vaqt: ketma-ket ikki `app` hodisasi orasidagi farq birinchisining dasturiga yoziladi; farq 5 daqiqadan katta bo’lsa 5 daqiqa deb olinadi.
5. Hisob-kitob SQL so’rovlari bilan bajariladi. Baza ochilganda `CREATE INDEX IF NOT EXISTS events_kind_ts ON events (kind, ts_ms)` bajariladi.
6. Ko’rinish: `recharts` ustunli diagrammalari va jadvallar.
7. Eksport: `rust_xlsxwriter` bilan `.xlsx`, har hisobot alohida varaqda; saqlash oynasi; `audit`ga `report_export`.
8. Buyruqlar: `report_top_sites`, `report_blocked`, `report_apps`, `report_lessons`, `report_applocker`, `report_export`.
9. Testlar: har hisobot funksiyasi tayyor hodisalar to’plami bilan; `base_domain`; eksport qilingan fayl ochiladi va varaqlar soni to’g’ri.

**Tekshiruv.**

- VM’da qo’lda ochilgan 5 ta sayt hisobotda to’g’ri son bilan ko’rinadi.
- 500000 qatorli sinov bazasida har hisobot 2 soniyadan tez chiqadi.

### Stage 5.9 — Phase 5 dars sinovi

**Maqsad:** himoyaning to’liqligini chetlab o’tish urinishlari bilan sinash.

1. `cargo xtask set-version 0.5.0`; paket tarqatiladi. Kengaytma do’konlarda tasdiqlangan bo’lsa, siyosatda `browser.force_extension` yoqiladi.
2. Jadvaldagi sinovlar bajariladi, natijalar `docs/TESTLOG.md`ga yoziladi.
3. Ikki-uch nafar texnikaga qiziquvchi o’quvchiga cheklovni chetlab o’tishga urinish taklif etiladi; topilgan har yo’l `docs/TESTLOG.md`ga yoziladi va yopiladi yoki `docs/BLOCKERS.md`ga kiritiladi.
4. `v0.5.0` tegi, `p5-ok` snapshot.

| Sinov | Kutilgan natija |
| --- | --- |
| `youtube.com` ochiq, `youtube.com/shorts` blokda | Shorts har yo’l bilan bloklanadi |
| O’quvchi blok sahifasidan ruxsat so’raydi | o’qituvchida so’rov ko’rinadi; ruxsat berilgach sayt ochiladi |
| Import qilingan katta ro’yxat `hard` darajada | ro’yxatdagi saytlar ochilmaydi, o’qituvchi ham ocha olmaydi |
| Inkognito, mehmon rejimi, yangi profil | mavjud emas |
| Boshqa kengaytma (masalan VPN) o’rnatish | rad etiladi |
| Windows proksi sozlamasini o’zgartirish | `Student`ga ruxsat yo’q |
| Tashqi DNS’ga to’g’ridan-to’g’ri so’rov | javob yo’q |
| Ko’chma brauzer fleshkadan | `enforce` rejimida ishga tushmaydi |
| Muzlatilgan kompyuter qayta yuklanadi | ish stoli chiqqach 20 soniya ichida hamma himoya kuchda |
| Hisobotdagi sonlar | qo’lda sanalgan sonlarga teng |

## Phase 6 — Internet yo’li

Bu Phase oxirida o’qituvchi maktabdan tashqarida turib ham dars o’tadi: kompyuterlarni ko’radi, qulflaydi, saqlangan shablonni yoqadi, ekranini va ovozini uzatadi. Doimiy sozlamalar avvalgidek faqat LAN’da o’zgaradi; internet uzilsa LAN’dagi hamma narsa ishlashda davom etadi.

**Natija:** versiya `0.6.0` va ishlab turgan Linor Relay serveri. **Kirish sharti:** Phase 5 dars sinovi o’tgan. **Tamoyil:** rele faqat shifrlangan paketlarni uzatadi; buyruqlarni o’qiy olmaydi va o’zgartira olmaydi.

### Stage 6.1 — Linor Relay’ni joylashtirish

**Maqsad:** ochiq internetda turgan, tanlangan iroh versiyasiga mos rele serveri.

1. Odam tayyorlaydi: ochiq IPv4 manzilli virtual server (Ubuntu LTS, kamida 1 vCPU va 1 GB xotira) va shu manzilga yo’naltirilgan domen nomi (masalan `relay.<domen>`).
2. Model `iroh-relay` crate’ining hujjatini mahalliy cargo registry’dan o’qiydi (`~/.cargo/registry/src/` ichidagi `iroh-relay-<versiya>` papkasidagi `README.md` va namuna konfiguratsiya). Versiya `docs/DECISIONS.md`dagi iroh versiyasiga mos bo’lishi shart. Kerakli ma’lumot u yerda topilmasa, A.3.2 bo’yicha to’siq yoziladi.
3. Model `deploy/relay/` ichida to’rtta fayl yozadi: `relay.toml` (domen nomi va TLS sertifikatini avtomatik olish sozlamasi bilan; o’zgaruvchilar `RELAY_HOSTNAME`, `CONTACT_EMAIL`), `linor-relay.service` (systemd; alohida `linor-relay` foydalanuvchisi; `Restart=always`), `install.sh` (dasturni hujjatdagi usulda o’rnatadi, foydalanuvchi yaratadi, fayllarni joylaydi, xizmatni yoqadi), `README.md` (qadam-baqadam yo’riqnoma va ochilishi kerak bo’lgan portlar ro’yxati).
4. Odam `install.sh`ni serverda bajaradi, firewall’da faqat yo’riqnomadagi portlarni va SSH’ni ochadi, avtomatik xavfsizlik yangilanishlarini yoqadi.
5. `spikes/relay-check`: Stage 0.2 dagi sinov dasturining nusxasi, endpoint E.1 dagi `ep_net` qatori bo’yicha (`RelayMode::Custom`, bitta rele). Server tomoni maktab tarmog’idagi kompyuterda, mijoz boshqa tarmoqda (masalan telefon orqali internet) ishga tushiriladi; manzil `EndpointAddr::new(peer).with_relay_url(url)`.
6. Hisobot `docs/spikes/relay.md`. Natija kalitlari: `relay_ok`, `relay_rtt_ms`, `connect_time_s`. `relay_ok` `no` bo’lsa, Phase to’xtaydi va to’siq yoziladi.
7. `consts.rs`ga `DEFAULT_RELAY_URL` qo’shiladi (odam bergan manzil).
8. Odam serverga tashqi mavjudlik tekshiruvini (har 5 daqiqada) ulaydi.

**Tekshiruv.**

- `relay-check` ikki xil tarmoqdan ulanadi; `connect_time_s` 10 dan kichik.
- Server qayta yuklangach rele o’zi ishga tushadi.

### Stage 6.2 — `ep_net` va xona hujjatini yangilash

**Maqsad:** agent va o’qituvchi ilovasi rele orqali ham ulana oladi; rele manzili xona hujjatida keladi.

1. `linor-net::endpoint`: `build_net_endpoint(seed, port, relay_url)` E.1 bo’yicha va `net_addr(pk, relay_url)`.
2. Agent: `room.relay_url` `null` bo’lmasa `ep_net` quriladi va unga faqat `ALPN_SESSION` ro’yxatdan o’tkaziladi. Ulanishlar o’sha D.6 tartibida qabul qilinadi, `via` = `Net`. `ep_net` ishlayotgan bo’lsa `caps`ga `net` qo’shiladi. Rele bilan aloqa holati o’zgarganda logga yoziladi.
3. `ensure_state()`ga qadam: `relay_url` bor bo’lsa `Linor Net` firewall qoidasi (kiruvchi UDP 47800, istalgan manzildan).
4. `OPS` jadvaliga Phase 6 qatorlari qo’shiladi. `room.put` tekshiruvlari: `kind` `room`; `signer` saqlangan `org_pk`ga teng va imzo to’g’ri; `payload.org_pk` va `payload.room_id` joriylariga teng. Keyin `room.json` atomik yoziladi, eski `ep_net` yopiladi va yangi manzil bilan qayta quriladi (service qayta ishga tushmaydi), dvigatel yangi rele hosti bilan qayta quriladi (F.4 ning 2-qadami).
5. O’qituvchi ilovasi, Boshqaruvda “Internet orqali ulanish” varag’i: rele manzili maydoni (standart `DEFAULT_RELAY_URL`); “Tekshirish” tugmasi (o’z `ep_net`ini qurib, rele bilan aloqani 10 soniya kutadi); har xona uchun yoqish belgisi.
6. Xona uchun yoqilganda: xona hujjati `relay_url` bilan tashkilot kaliti orqali qayta imzolanadi va bazaga yoziladi. Fon vazifasi har 30 soniyada LAN’dagi har `active` kompyuterga yangi hujjatni `room.put` bilan yuboradi; yuborilgan hujjat xeshi `meta.room_sync` kalitida saqlanadi (`{ "<agent_pk>": "<sha256>" }`). O’chirilganda `relay_url` `null` bilan xuddi shu yo’l.
7. Varaqda eslatma turadi: yangi kompyuterlar uchun `.lnrroom` faylini qayta eksport qilish kerak.
8. O’qituvchi ilovasi kamida bitta xonada `relay_url` bo’lsa, ochilganda o’z `ep_net`ini quradi.
9. Testlar: `room.put` tekshiruvlari (boshqa tashkilot, boshqa xona, buzilgan imzo); hujjat almashganda `ep_net` qayta qurilishi (endpoint yaratish trait orqali almashtiriladi).

**Tekshiruv.**

- Xona uchun internet yoqilgach, VM’da `hello` javobidagi `caps` ichida `net` bor.
- `dev call` (rele manzili bilan, `--net` bayrog’i qo’shiladi) boshqa tarmoqdan `status.get` javobini oladi.

### Stage 6.3 — Ulanish menejeri: LAN birinchi, internet zaxira

**Maqsad:** o’qituvchi ilovasi har kompyuter uchun yo’lni o’zi tanlaydi va LAN paydo bo’lishi bilan unga qaytadi.

1. Har kompyuter uchun yo’l holati: `None`, `Lan`, `Net`. O’tishlar sof funksiya bilan belgilanadi (kirish: hodisa va joriy holat; chiqish: yangi holat va harakatlar).
2. Qoidalar: kompyuter LAN’da ko’ringan bo’lsa (E.2) faqat `ep_lan` ishlatiladi. LAN’da ko’rinmasa va xonada `relay_url` bo’lsa, `ep_net` orqali ulanishga uriniladi (chegara 10 soniya); muvaffaqiyatsiz bo’lsa 15 soniyadan keyin qayta uriniladi.
3. `Net` holatida LAN javobi kelsa: LAN ulanishi ochiladi, `hello`, o’sha `lesson_id` bilan `lesson.claim`, `resync`; shundan keyin internet ulanishi yopiladi.
4. `Lan` holatida ulanish uzilsa: 3 soniyadan keyin bir marta LAN’da qayta uriniladi; bo’lmasa `Net`ga o’tiladi.
5. Internet yo’lida kompyuter “onlayn” deb faqat ulanish ochiq bo’lganda hisoblanadi.
6. Kartochkada yo’l belgisi ko’rinadi (`LAN` yoki `Internet`). Kamida bitta kompyuter internet orqali ulangan bo’lsa, sahifa tepasida `net.mode_banner` matni turadi: qaysi imkoniyatlar faqat LAN’da ishlashi sanab o’tiladi.
7. Internet orqali ulangan kompyuter maqsadlar ichida bo’lsa: qoidalarni qo’lda kiritish maydonlari o’chiriladi va faqat shablonlar ro’yxati qoladi; fayl tarqatish va yig’ish (Phase 7) o’chiriladi. Boshqaruv amallari faqat LAN’da ko’ringan kompyuterlarga qo’llanadi, qolganlari uchun `error.lan_only` matni ko’rsatiladi.
8. Testlar: yo’l holat mashinasi (kamida 12 ta o’tish); yo’l almashganda dars uzilmasligi (soxta agent bir xil `lesson_id`ni qabul qiladi).

**Tekshiruv.**

- O’qituvchi noutbuki boshqa tarmoqda: 15 soniya ichida kompyuterlar `Internet` belgisi bilan onlayn bo’ladi; qulflash 2 soniya ichida ishlaydi.
- Noutbuk maktab tarmog’iga ulangach, 15 soniya ichida belgilar `LAN`ga o’zgaradi va dars davom etadi.

### Stage 6.4 — Internet yo’lidagi cheklovlar

**Maqsad:** “doimiy sozlama faqat LAN’da” qoidasi kod va testlar bilan kafolatlanadi.

1. Jadvalli test: E.5 dagi har buyruq `via` = `Net` konteksti bilan chaqiriladi va natija kutilgan ro’yxat bilan solishtiriladi (ruxsat yoki `lan_only`). Kutilgan ro’yxat testning o’zida alohida yozilgan; `OPS` jadvali bilan farq qilsa test yiqiladi.
2. Test: `ep_net`ga `linor/admin/1` bilan ulanishga urinish muvaffaqiyatsiz tugaydi (bu ALPN u yerda yo’q).
3. Agent internet yo’lida so’rov parametrlarini o’zi cheklaydi: `screen.thumb`da `interval_ms` 2000 dan kichik bo’lsa 2000, `max_w` 320 dan katta bo’lsa 320; `screen.view`da `fps` 5 dan, `max_w` 1280 dan oshmaydi.
4. `docs/SECURITY.md` yoziladi: har tahdid uchun nima bo’lishi va nima himoya qilishi. Majburiy bandlar: foydalanuvchi sessiyasida ishlaydigan SYSTEM huquqli helper (eng katta hujum yuzasi; 1.5 dagi helper va pipe qoidalari); foydalanuvchi yoza oladigan papkalar (A.5 ning 7-bandi); ishonchsiz UI (o’quvchi uni o’chira oladi, shuning uchun kirish oynasi va namoyish kafolat emas, faqat qulay to’siq); rele egallab olinsa (faqat uzish yoki kechiktirish mumkin); o’qituvchi kompyuteri o’g’irlansa (ruxsatnoma bekor qilinguncha sessiya amallari; bekor qilish LAN’da alohida bekor qilish hujjati bilan); yordamchi admin yomon niyatli bo’lsa (D.8); o’quvchi kompyuteri o’g’irlansa; tashkilot kaliti zaxirasi yo’qolsa; LAN’dagi begona qurilma va adashib tasdiqlangan kompyuter; soati noto’g’ri kompyuter (D.4 ning 8-qadami); dasturlar nazoratining cheklovlari (5.6).

**Tekshiruv.**

- `cargo test -p linor-agent net_matrix` o’tadi.
- Internet orqali ulangan holda siyosatni nashr qilishga urinish `error.lan_only` matnini ko’rsatadi.

### Stage 6.5 — Masofadan kuzatishni tejamkor qilish

**Maqsad:** internet orqali kuzatish maktabning internet tezligini band qilib qo’ymaydi.

1. Internet yo’lidagi standart sozlamalar: `screen.thumb` uchun `interval_ms` 3000, `max_w` 240, `quality` 45; ko’rish oynasi uchun uchinchi tayyor sozlama “Tejamkor” (`max_w` 960, `fps` 3, `quality` 45), internet yo’lida u standart.
2. Faqat ekranda ko’rinib turgan kartochkalar uchun `screen.thumb` oqimi ochiq turadi; ko’rinishdan chiqqan kartochkaning oqimi 5 soniyadan keyin yopiladi (faqat internet yo’lida).
3. Sozlamalarga “Internet tezligi chegarasi” qo’shiladi (standart 4 Mbit/s). Xonaning umumiy qabul tezligi 10 soniya davomida chegaradan oshsa, kichik ekranlar oralig’i ikki baravar qilinadi (12000 ms dan oshmaydi); 60 soniya chegaraning yarmidan past tursa, bir bosqich qaytariladi.
4. Testlar: sozlama tanlash funksiyasi; tezlikka qarab moslashish funksiyasi.

**Tekshiruv.**

- 12 ta kompyuterni internet orqali kuzatishda umumiy tezlik 2 Mbit/s dan oshmaydi.

### Stage 6.6 — Masofaviy namoyish: xona ichidagi tarqatuvchi

**Maqsad:** masofadagi o’qituvchi ekranini bitta oqim bilan yuboradi; xonadagi bitta agent uni LAN orqali qolganlarga tarqatadi.

1. Agentning `ep_lan`iga `ALPN_PEER` ro’yxatdan o’tkaziladi. Bu ALPN’da birinchi so’rov `hello` (`args.grant`) bo’lishi shart. Qabul qilish shartlari, shu tartibda: `kind` `grant`; `check_teacher_signed` o’tadi; `signer` joriy dars egasining `owner_pk`siga teng; `payload.distributor_pk` ulanishning `peer_pk`siga teng; `payload.room_id` o’z xonasiga teng; `not_after_ms` o’tmagan. Bittasi bajarilmasa `unauthorized`.
2. Shartlar o’tgach, shu ulanishdan kelgan `demo.*` va `audio.*` buyruqlari dars egasidan kelgandek bajariladi. Agent bir vaqtda faqat bitta tarqatuvchini qabul qiladi.
3. `relay.start` (tarqatuvchi bo’ladigan agentda): `grant` saqlanadi; agent o’zi E.2 bo’yicha so’rov yuborib, 3 soniya davomida `targets`dagi agentlarning LAN manzillarini yig’adi; har biriga `linor/peer/1` bilan ulanadi va `hello` yuboradi. Javob: `{ connected: [...], failed: [...] }`.
4. Shundan keyin o’qituvchidan kelgan `demo.start`, `demo.frames`, `demo.stop` (va `audio.*`) tarqatuvchining o’zida bajariladi va ulangan har agentga uzatiladi. Plitka kadrlari uchun `TileStore::apply_remote(frame)` qo’shiladi: kelgan plitkalar versiyasi bilan saqlanadi va har maqsad uchun alohida `TileSender` ishlaydi, shunda sekin kompyuter boshqalarni to’xtatmaydi.
5. `relay.stop`: maqsadlarga `demo.stop` va `audio.stop` yuboriladi, ulanishlar yopiladi. `end_lesson`ga qadam: tarqatish to’xtatiladi.
6. O’qituvchi ilovasi: namoyish maqsadlari ichida internet orqali ulangan kamida ikkita kompyuter bo’lsa, tarqatuvchi tanlanadi: oxirgi `status.get` javob vaqti eng qisqa bo’lgan kompyuter. Ilova `grant` hujjatini o’qituvchi kaliti bilan imzolaydi (`not_after_ms` = hozir + 4 soat), `relay.start` yuboradi va namoyishni faqat tarqatuvchiga uzatadi. `failed` ro’yxatidagi kompyuterlarga oqim to’g’ridan-to’g’ri yuboriladi.
7. Tarqatuvchi uzilsa, ilova boshqasini tanlaydi va namoyishni qayta boshlaydi.
8. Testlar: `grant` tekshiruvining olti sharti alohida; uchta agent bitta jarayonda (loopback) tarqatuvchi orqali bir xil tasvirga keladi; tarqatuvchi uzilganda qayta tanlash.

**Tekshiruv.**

- Boshqa tarmoqdagi noutbukdan namoyish: ikkala VM tasvirni ko’rsatadi, o’qituvchi tomonidagi chiquvchi tezlik bitta oqimnikiga teng.
- Tarqatuvchi VM o’chirilsa, 20 soniya ichida ikkinchisi tasvirni to’g’ridan-to’g’ri oladi.

### Stage 6.7 — Ovoz

**Maqsad:** o’qituvchining ovozi o’quvchi kompyuterlarida eshitiladi. Bu Stage faqat `webcodecs_audio_ok` = `yes` bo’lsa bajariladi. O’quvchi mikrofoni hech qachon yozib olinmaydi.

1. O’qituvchi frontend’i: `getUserMedia` (`echoCancellation` va `noiseSuppression` yoqiq), `MediaStreamTrackProcessor`, `AudioEncoder` (`codec` `opus`, 48000 Hz, 1 kanal, 24000 bit/s). Har kodlangan bo’lak baytlari backend’ga uzatiladi.
2. Backend: `audio_start()` har maqsadga (yoki faqat tarqatuvchiga) `audio.start` va `audio.frames` oqimini ochadi; har bo’lak bitta ikkilik freym. Sekin maqsadda yozish navbati 50 bo’lakdan oshsa, eng eski bo’laklar tashlab yuboriladi. `audio_stop()` oqimlarni yopadi.
3. Agent: `audio.start` UI’ga uzatiladi; `audio.frames` bo’laklari UI pipe’iga yoziladi; `audio.stop` yoki dars tugashi UI’ga `audio.stop` yuboradi.
4. O’quvchi UI: ovoz davomida ko’rinmaydigan `audio` oynasi ochiladi. Unda `AudioDecoder` bo’laklarni ochadi va Web Audio orqali 100 ms li bufer bilan ijro etadi; kechikish 500 ms dan oshsa bufer tashlab yuboriladi. `tauri.conf.json`da WebView2 uchun `--autoplay-policy=no-user-gesture-required` parametri beriladi.
5. O’qituvchi ilovasi: dars panelida “Mikrofon” tugmasi va kirish balandligi ko’rsatkichi. Birinchi bosishda mikrofon ruxsati so’raladi. `DesiredState`ga `audio: bool` qo’shiladi; kech ulangan kompyuter `resync`da ovozga qo’shiladi.
6. Testlar: bo’laklarni tashlash qoidasi; agentdagi ovoz yo’li soxta UI bilan; frontend’da kodlovchi sozlamasi soxta `AudioEncoder` bilan.

**Tekshiruv.**

- O’qituvchi gapirganda ikkala VM’da ovoz 1 soniyadan kam kechikish bilan eshitiladi.
- 10 daqiqa uzluksiz ovozda kechikish o’smaydi.

### Stage 6.8 — Phase 6 dars sinovi

**Maqsad:** masofaviy darsni va internet uzilishlarini haqiqiy sharoitda sinash.

1. `cargo xtask set-version 0.6.0`; paket LAN orqali tarqatiladi; xona uchun internet yoqiladi.
2. Jadvaldagi sinovlar bajariladi, natijalar `docs/TESTLOG.md`ga yoziladi.
3. Bitta to’liq masofaviy dars: o’qituvchi maktabdan tashqarida, o’quvchilar sinfda.
4. `v0.6.0` tegi, `p6-ok` snapshot.

| Sinov | Kutilgan natija |
| --- | --- |
| Boshqa tarmoqdan ulanish | 15 soniya ichida kompyuterlar onlayn |
| Qulflash, ochish, xabar | 2 soniya ichida |
| Shablonni yoqish | ishlaydi |
| Yangi qoida yozish, siyosat nashri, muzlatish, yangilash | rad etiladi, `error.lan_only` matni |
| Masofaviy namoyish, 12 kompyuter | kechikish 2 soniyadan kam; o’qituvchi tomonida bitta oqim |
| Ovoz | 1 soniyadan kam kechikish |
| Maktab interneti dars paytida uziladi | masofaviy dars to’xtaydi; `LESSON_TTL_MS`dan keyin ekranlar ochiladi; LAN’dagi o’qituvchi hech narsa sezmaydi |
| Internet umuman yo’q kun | LAN’dagi barcha imkoniyatlar ishlaydi |
| Rele serveri o’chiriladi | LAN ishlaydi; masofadan ulanishda tushunarli xato matni |
| O’qituvchi dars davomida maktab tarmog’iga kiradi | yo’l `LAN`ga o’tadi, dars uzilmaydi |

## Phase 7 — Dars vositalari

Bu Phase oxirida kompyuter oldida kim o’tirgani ma’lum bo’ladi, o’qituvchi fayl tarqatadi va ishlarni yig’adi, sayt va dastur ochadi, so’rovnoma va tezkor test o’tkazadi, o’quvchi kompyuterini masofadan boshqaradi va imtihon rejimini yoqadi.

**Natija:** versiya `0.7.0`. **Kirish sharti:** Phase 6 dars sinovi o’tgan. `OPS` jadvaliga Phase 7 qatorlari qo’shiladi; `caps`ga `tools` qo’shiladi. Bu Phase E.7 da “7.x da” deb qoldirilgan pipe xabarlarining maydonlarini belgilaydi.

### Stage 7.1 — O’quvchilar ro’yxati

**Maqsad:** admin sinflar va o’quvchilarni kiritadi; ro’yxat imzolanib har agentga yetkaziladi.

1. O’qituvchi bazasi `schema_version` 3 ga ko’tariladi (F.9).
2. Boshqaruvda “O’quvchilar” varag’i: sinflar ro’yxati; o’quvchilar jadvali (ism, sinf, PIN bor-yo’qligi, faol); qo’shish, tahrirlash, faolsizlantirish.
3. CSV import: UTF-8 fayl, ajratgich `;` yoki `,` (birinchi qatordan aniqlanadi), ikki ustun: sinf va ism; qo’shtirnoq ichidagi maydonlar qo’llab-quvvatlanadi. Yakunda qo’shilgan, takror va xato qatorlar soni ko’rsatiladi.
4. PIN: “PIN yaratish” tanlangan o’quvchilarga tasodifiy 4 xonali PIN beradi va ro’yxatni (ism, sinf, PIN) bir marta ko’rsatadi; chop etish tugmasi bor. Bazada faqat `pin_salt` va `pin_hash` saqlanadi (B.6 dagi PIN parametrlari).
5. `roster_publish()`: Boshqaruv ochiq bo’lishi shart. `serial` = `meta.roster_serial` + 1; payload F.7 bo’yicha faol o’quvchilar va `seats` jadvalidan tuziladi; 2000 chegarasi tekshiriladi; hujjat tashkilot kaliti bilan imzolanib `meta.roster_doc`ga yoziladi.
6. Tarqatish: fon vazifasi har 30 soniyada LAN’dagi har `active` kompyuterga `roster.put` yuboradi, agar unga yuborilgan serial joriysidan kichik bo’lsa (`meta.roster_sync`: `{ "<agent_pk>": <serial> }`). `conflict` kelsa (kompyuterda teng yoki kattaroq serial saqlangan, masalan ilova zaxiradan tiklangan): xatodagi `stored_serial` shu kompyuter uchun `meta.roster_sync`ga yoziladi; u `meta.roster_serial`dan katta bo’lsa, `meta.roster_serial` shu qiymatga ko’tariladi va varaqda `roster.stale` ogohlantirishi chiqadi: undagi “Qayta nashr qilish” tugmasi `roster_publish()`ni bajaradi (Boshqaruv ochiq bo’lishi kerak). Boshqa xato kodlarida shu hujjat bu kompyuterga qayta yuborilmaydi va xato kodi ko’rsatiladi (2.7 ning 7-pointidagi kabi); tarmoq xatosida keyingi siklda qayta uriniladi.
7. Agent, `roster.put`: `kind` `roster`; `check_admin_signed`; `serial` D.8 ning 1-qoidasiga mos (`conflict` yoki `bad_request`); F.7 ning 4-bandi. Keyin `state\roster.json` atomik yoziladi va xotiradagi ro’yxat yangilanadi.
8. “Xona siyosati” varag’iga “O’quvchi kirishi” bo’limi qo’shiladi: `login.mode` va `login.auto_logout_min`; shu varaqning “Dasturlar” bo’limiga `apps.launchers` ro’yxati tahrirchisi qo’shiladi.
9. Testlar: CSV tahlilchisi; PIN xeshi va tekshiruvi; payload tuzish; `roster.put` tekshiruvlari.

**Tekshiruv.**

- 30 o’quvchili CSV import qilinadi, PIN’lar yaratiladi, ro’yxat nashr etiladi; VM’da `state\roster.json` paydo bo’ladi.

### Stage 7.2 — O’tirish xaritasi

**Maqsad:** kartochkalar sinfdagi haqiqiy joylashuvni aks ettiradi; har sinf uchun kim qayerda o’tirishi belgilanadi.

1. Xona sahifasida ikki ko’rinish: “To’r” va “Joylashuv”. “Joylashuv”da kartochkalar sichqoncha bilan suriladi; `seat_x` va `seat_y` `agents` jadvalida saqlanadi (to’r qadami 20 piksel).
2. “Sinfni joylashtirish” oynasi: sinf tanlanadi; har kompyuter uchun o’quvchi ochiladigan ro’yxatdan tanlanadi; “Alifbo bo’yicha” tugmasi o’quvchilarni kompyuter nomlari tartibida taqsimlaydi. Natija `seats` jadvaliga yoziladi.
3. `seats` o’zgarsa, “O’quvchilar” varag’ida `roster.unpublished` belgisi chiqadi.
4. Dars boshlash oynasiga ixtiyoriy “Sinf” tanlovi qo’shiladi; tanlov `DesiredState.class`da va `meta.last_class_<room_id>`da saqlanadi.
5. Testlar: alifbo bo’yicha taqsimlash; to’r qadamiga yaxlitlash.

**Tekshiruv.**

- Kartochkalar joylashuvi ilova qayta ochilganda saqlanib qoladi.

### Stage 7.3 — O’quvchining kirishi

**Maqsad:** agent hozir qaysi o’quvchi ishlayotganini biladi va loglarga uning identifikatorini yozadi.

1. Agent holatiga `student: Option<{ id, name }>` qo’shiladi; u `status.student`da ko’rinadi va har yangi hodisaning `student_id` ustuniga yoziladi. Kirishda `login`, chiqishda `logout` hodisasi yoziladi.
2. Pipe xabarlari (E.7 ga qo’shimcha maydonlar). `login.show` (agent → ui): `classes` (satrlar), `students` (`id`, `name`, `class`, `has_pin`). `login.try` (ui → agent): `rid`, `student_id`, `pin`; javob `re`, xatoda `msg` = `wrong_pin` yoki `locked`. `login.assign` (agent → ui): `student_id`, `name`. `login.confirm` (ui → agent): `ok`.
3. `login.mode` = `pin`: foydalanuvchi sessiyasi boshlanganda va har chiqishdan keyin agent `login.show` yuboradi. UI to’liq ekranli, doim ustda turadigan kirish oynasini ochadi: sinf, ism, PIN. Oyna ochiq paytda agent `KF_FOCUS` kalitlarini yoqadi. `login.try`da PIN Argon2id bilan tekshiriladi; bitta o’quvchi uchun ketma-ket 5 xatodan keyin 60 soniya `locked`.
4. `login.mode` = `seat`: dars boshlanganda va sinf tanlangan bo’lsa, o’qituvchi ilovasi har kompyuterga `seats`dagi o’quvchi bilan `student.assign` yuboradi. Agent UI’ga `login.assign` yuboradi; UI o’ng yuqori burchakda 30 soniyalik kichik oyna ko’rsatadi: “Siz \<ism>misiz?” va ikki tugma. “Ha” yoki vaqt tugashi `login.confirm` `ok` = `true` yuboradi. “Yo’q” `ok` = `false` yuboradi: agent tayinlovni bekor qiladi va `login.show` yuboradi.
5. `student.assign` istalgan rejimda o’qituvchi tomonidan qo’lda ham chaqirilishi mumkin (kartochka menyusi: “O’quvchini belgilash”). `student.logout` o’quvchini chiqaradi.
6. Chiqish holatlari: `student.logout`; tray menyusidagi `tray.logout` bandi (UI `login.confirm` `ok` = `false` yuboradi); `login.auto_logout_min` daqiqa harakatsizlik (helper’ning `idle` xabari bo’yicha); foydalanuvchi sessiyasi tugashi; `seat` rejimida dars tugashi (`end_lesson`ga qadam).
7. Shaxsiy papka va `login.state`. Agent o’quvchi holati har o’zgarganda va UI `ready` yuborganda UI’ga `login.state` xabarini yuboradi: `student` (`id`, `name`, `class`) yoki `null`. Papka bilan bog’liq hamma ishni UI bajaradi (A.5 ning 7-bandi): `student` bor bo’lsa `C:\LinorData\Students\<student_id>\` papkasini yaratadi va `C:\LinorData\Mening papkam` nomli junction’ni shu papkaga yo’naltiradi (`linor-win::fs::set_junction` bilan, buyruq satrisiz); `null` bo’lsa junction’ni o’chiradi. Kirish bo’lmasa fayl amallari uchun asos papka `C:\LinorData\Umumiy\`.
8. Cheklov kodga izoh va `docs/SECURITY.md`ga yoziladi: hamma o’quvchi bitta Windows akkauntida ishlagani uchun shaxsiy papkalar bir-biridan operatsion tizim darajasida ajratilmagan.
9. Testlar: PIN tekshiruvi va qulflanish (`FakeClock`); tayinlash va rad etish oqimi soxta UI bilan; har chiqish holati; hodisalarga `student_id` yozilishi.

**Tekshiruv.**

- `pin` rejimida VM yoqilganda kirish oynasi chiqadi; noto’g’ri PIN rad etiladi; to’g’ri PIN’dan keyin kartochkada o’quvchi ismi ko’rinadi.
- `seat` rejimida dars boshlanishi bilan har VM’da tasdiq oynasi chiqadi.
- Jurnalda yangi qatorlar o’quvchi ismi bilan ko’rinadi.

### Stage 7.4 — Fayl tarqatish va yig’ish

**Maqsad:** o’qituvchi faylni hamma o’quvchiga yuboradi va bajarilgan ishlarni bitta papkaga yig’adi (faqat LAN).

1. Fayl amallarini agent emas, UI jarayoni foydalanuvchi tokeni bilan bajaradi (A.5 ning 7-bandi); agent faqat baytlarni o’qituvchi va UI orasida uzatadi. Asos papka: o’quvchi kirgan bo’lsa uning shaxsiy papkasi, aks holda `C:\LinorData\Umumiy\`. UI ulanmagan bo’lsa `files.push` va `files.collect` `not_found` qaytaradi.
2. Nom qoidasi agentda ham, UI’da ham tekshiriladi: `name` va `folder` 1–120 belgi; ichida `\`, `/`, `:`, `*`, `?`, `"`, `<`, `>`, `|` belgilari va `..` yo’q; oxiri nuqta yoki bo’sh joy bilan tugamaydi. UI yozishdan va o’qishdan oldin `<asos>\<folder>` papkasi va undagi har fayl reparse point emasligini tekshiradi (`FILE_ATTRIBUTE_REPARSE_POINT`). Papkaning o’zi reparse point bo’lsa butun amal rad etiladi: UI `re`da xato qaytaradi (`msg` = `unsafe_path`) va agent o’qituvchiga `forbidden` qaytaradi. Ichidagi reparse point’lar tashlab ketiladi.
3. `files.push`: `size` 200 MiB dan oshsa yoki C: diskidagi bo’sh joy 2 GB dan kam bo’lsa (3.6 dagi `disk_free_mb()`) `too_large`. Agent UI’ga `file.save` yuboradi (`rid`, `folder`, `name`, `size`, `sha256`); UI `<asos>\<folder>\<name>.part` faylini ochadi va `re` qaytaradi. Keyin agent har qabul qilgan bo’lakni `file.chunk` (`rid`) xabari va bitta ikkilik freym qilib uzatadi. Oxirida agent o’zi hisoblagan xeshni `sha256` bilan solishtirib `file.end` yuboradi (`rid`, `commit`). `commit` `true` bo’lsa UI faylni qayta nomlaydi (shu nomli fayl bor bo’lsa `  (2) `, `  (3) ` qo’shimchasi bilan) va 8 soniyalik bildirishnoma ko’rsatadi (“Ochish” tugmasi papkani Explorer’da ochadi); `false` bo’lsa `.part` faylini o’chiradi. Agent `file` hodisasini yozadi va o’qituvchiga javob qaytaradi.
4. `files.collect`: agent UI’ga `file.collect` yuboradi (`rid`, `folder`). UI `<asos>\<folder>\` ichidagi fayllarni rekursiv sanaydi (ko’pi bilan 200 ta fayl, jami 500 MiB; ortiqchasi tashlab ketiladi) va har fayl uchun `file.data` (`rid`, `rel_path`, `size`) xabari hamda uning baytlarini 1 MiB li ikkilik freymlarda yuboradi; `rel_path` bo’laklari `/` bilan ajratiladi; oxirida `re` (`count`, `skipped`). Agent UI’dan kelgan ma’lumotga ishonmaydi: `rel_path`ning har bo’lagi nom qoidasiga mosligini, fayllar soni 200 dan va jami hajm 500 MiB dan oshmasligini, har faylning baytlari e’lon qilingan `size`ga tengligini o’zi ham tekshiradi; buzilsa uzatishni to’xtatadi va o’qituvchiga `internal` qaytaradi. Tekshiruvdan o’tgan har faylni o’qituvchiga `file` hodisasi va baytlari bilan uzatadi, oxirida `done` yuboradi.
5. O’quvchining o’zi topshirishi: tray menyusidagi `tray.submit` bandi fayl tanlash oynasini ochadi; UI tanlangan faylni (100 MiB gacha) o’zi `<asos>\Topshiriq\` papkasiga nusxalaydi. Bu amalda agent qatnashmaydi.
6. O’qituvchi ilovasi, “Fayl tarqatish”: fayllar tanlanadi, papka nomi kiritiladi (standart `Dars`); bir vaqtda 4 ta kompyuterga yuboriladi; har kompyuter bo’yicha natija ko’rsatiladi.
7. “Ishlarni yig’ish”: papka nomi (standart `Topshiriq`). Fayllar `%USERPROFILE%\Documents\Linor\<xona>\<sana>\<o'quvchi ismi yoki kompyuter nomi>\` ichiga yoziladi; xona va o’quvchi nomidagi fayl tizimi uchun yaroqsiz belgilar `_` bilan almashtiriladi. Kelgan `rel_path` to’liq yo’l bo’lsa yoki uning biror bo’lagi 2-pointdagi nom qoidasiga mos kelmasa (jumladan `..`), fayl tashlab ketiladi. Yakunda papkani ochish tugmasi chiqadi.
8. Testlar: nom qoidasi (yo’ldan chiqishga urinishlar); takror nomga qo’shimcha; yig’ishdagi chegaralar; reparse point bo’lgan papka va fayl rad etilishi (test o’zi junction yaratadi); xesh mos kelmaganda `.part` o’chirilishi; o’qituvchi tomonida xavfli `rel_path` rad etilishi.

**Tekshiruv.**

- 50 MB li fayl ikkala VM’ga yetib boradi va xeshi mos.
- O’quvchi `Topshiriq` papkasiga qo’ygan fayllar o’qituvchi kompyuterida o’quvchi nomli papkada paydo bo’ladi.
- Internet orqali ulangan kompyuterga fayl tarqatish `lan_only` qaytaradi.
- `Student` `Topshiriq` papkasini `C:\ProgramData\Linor\Student\state` papkasiga junction qilib qo’yadi: yig’ishda hech bir fayl kelmaydi. `Dars` papkasini `C:\Windows`ga junction qilib qo’yadi: tarqatish rad etiladi va `C:\Windows`da yangi fayl paydo bo’lmaydi.
- Fayl tarqatilayotganda uni yozayotgan jarayon `linor-student-ui.exe` (foydalanuvchi `Student`) ekani Resource Monitor’da ko’rinadi.

### Stage 7.5 — Sayt va dastur ochish, yopish, ovoz

**Maqsad:** o’qituvchi hamma kompyuterda bir xil sayt yoki dasturni ochadi va chalg’ituvchi dasturni yopadi.

1. `site.open`: `url` `http://` yoki `https://` bilan boshlanishi va 2000 belgidan oshmasligi shart. `open` (agent → ui): `url`. UI uni `linor-win::shell::open_url` (`ShellExecuteW`) bilan standart brauzerda ochadi.
2. `app.run`: `launcher_id` asosiy siyosatdagi `apps.launchers`dan qidiriladi; topilmasa `not_found`. `run` (agent → ui): `path`, `args`. UI dasturni foydalanuvchi nomidan ishga tushiradi.
3. `app.close`: `exe` `PROTECTED_EXE`da bo’lsa `bad_request`. Helper shu nomli jarayonlarning yuqori darajali oynalariga `WM_CLOSE` yuboradi; 5 soniyadan keyin qolgan jarayonlarni yopadi.
4. `sound.mute`: helper standart ovoz chiqarish qurilmasini `IAudioEndpointVolume::SetMute` bilan o’chiradi yoki yoqadi. `on` = `true` paytida har 2 soniyada holat tekshirilib qayta o’chiriladi. Chaqiruv SYSTEM nomidan ishlamasa, xuddi shu amal UI jarayoniga ko’chiriladi va bu `docs/DECISIONS.md`ga yoziladi.
5. O’qituvchi ilovasi asboblari: “Saytni ochish”, “Dasturni ishga tushirish” (siyosatdagi ro’yxatdan), “Dasturni yopish” (xonada hozir faol dasturlar ro’yxatidan), “Ovozni o’chirish”. `DesiredState`ga `muted: bool` qo’shiladi.
6. Testlar: `url` tekshiruvi; noma’lum `launcher_id`; himoyalangan nom.

**Tekshiruv.**

- Kiritilgan sayt ikkala VM’da ochiladi (bloklangan bo’lsa blok sahifasi chiqadi).
- Siyosatdagi dastur ikkala VM’da ishga tushadi; “Dasturni yopish” uni yopadi.
- Ovoz o’chirilgach o’quvchi uni qayta yoqsa, 2 soniya ichida yana o’chadi.

### Stage 7.6 — So’rovnoma va tezkor test

**Maqsad:** o’qituvchi savol beradi, javoblar jonli yig’iladi.

1. `poll.start`: `question` 1–300 belgi; `options` 2–6 ta, har biri 1–100 belgi; `duration_s` 10–600. `poll.show` (agent → ui): `poll_id`, `question`, `options`, `duration_s`. UI 480x360 o’lchamli, doim ustda turadigan oyna ochadi.
2. `poll.answer` (ui → agent): `poll_id`, `option` (variant tartib raqami, 0 dan). Agent har so’rovnomaga bitta javob qabul qiladi va `events.sub`ga `poll_answer` yuboradi. Vaqt tugaganda yoki `poll.stop` kelganda oyna yopiladi.
3. O’qituvchi ilovasi, “So’rovnoma” oynasi: savol, variantlar, vaqt, ixtiyoriy to’g’ri javob. Natija jonli ustunli diagrammada; kartochkada har o’quvchining javobi ko’rinadi.
4. Tezkor test: savollar to’plami JSON faylda saqlanadi (`%USERPROFILE%\Documents\Linor\Tests\<nom>.json`): `{ "title": "...", "questions": [ { "text", "options", "correct", "duration_s" } ] }`. Test savollarni ketma-ket so’rovnoma qilib yuboradi; yakunda o’quvchi va savol kesimidagi natijalar jadvali chiqadi va `.xlsx`ga eksport qilinadi.
5. Testlar: `poll.start` tekshiruvi; ikkinchi javob rad etilishi; natijalarni yig’ish; test fayli formati.

**Tekshiruv.**

- So’rovnoma ikkala VM’da chiqadi, javoblar 1 soniya ichida diagrammada ko’rinadi.
- 5 savolli test oxirida eksport qilingan faylda har o’quvchining ballari to’g’ri.

### Stage 7.7 — Davomat va qo’l ko’tarish

**Maqsad:** dars davomida kim qatnashgani yoziladi; o’quvchi o’qituvchini chaqira oladi.

1. Davomat: dars faol va sinf tanlangan paytda `status.student` to’lgan har o’quvchi uchun `attendance` jadvaliga bitta qator yoziladi.
2. “Davomat” oynasi: sinf ro’yxati, har o’quvchi uchun “bor” yoki “yo’q”; qo’lda o’zgartirish mumkin; `.xlsx` eksport.
3. Qo’l ko’tarish: tray menyusidagi `tray.hand` bandi holatni almashtiradi; `hand` (ui → agent): `on`. Agent `events.sub`ga `hand` yuboradi. Dars tugaganda holat o’chiriladi.
4. O’qituvchi ilovasida kartochkada qo’l belgisi va bildirishnoma chiqadi; qo’l ko’targanlar ko’tarish tartibida ro’yxatda turadi.
5. Testlar: davomat qatorining takrorlanmasligi; qo’l holati dars tugaganda tozalanishi.

**Tekshiruv.**

- Dars oxirida davomat oynasida kirgan o’quvchilar “bor”, qolganlari “yo’q”.
- O’quvchi qo’l ko’targanda o’qituvchi ilovasida 1 soniya ichida belgi chiqadi.

### Stage 7.8 — Masofadan boshqarish

**Maqsad:** o’qituvchi ko’rish oynasidan o’quvchi kompyuterining sichqonchasi va klaviaturasini boshqaradi.

1. `input.start`: helper’ga `input.mode` yuboriladi. `exclusive` rejimida helper `BlockInput(TRUE)` chaqiradi (o’quvchining kiritishi to’xtaydi); `shared` rejimida chaqirmaydi.
2. `input.events` oqimidagi har JSON freym bitta hodisa; agent uni helper’ga `input.ev` qilib uzatadi. Hodisa shakllari: `{ "k": "move", "x", "y" }` (0–65535 oralig’ida, ekranga nisbatan); `{ "k": "down" }` va `{ "k": "up" }` (`b`: `left`, `right`, `middle`); `{ "k": "wheel", "dy" }`; `{ "k": "key", "vk", "down" }` (Windows virtual tugma kodi); `{ "k": "text", "s" }` (Unicode matn).
3. Helper hodisalarni `SendInput` bilan bajaradi: sichqoncha `MOUSEEVENTF_ABSOLUTE` bilan, matn `KEYEVENTF_UNICODE` bilan.
4. To’xtash: `input.stop`, oqim yopilishi, dars tugashi yoki 10 soniya hodisa kelmasligi. Har holatda helper `BlockInput(FALSE)` chaqiradi. O’qituvchi ilovasi boshqarish paytida har 3 soniyada joriy koordinata bilan `move` yuboradi.
5. O’qituvchi ilovasi: ko’rish oynasiga “Boshqarish” (`shared`) va “To’liq boshqarish” (`exclusive`) tugmalari qo’shiladi. Sichqoncha hodisalari `TileCanvas` ustidan olinadi va 0–65535 oralig’iga o’tkaziladi; harakat hodisalari sekundiga 30 tadan oshmaydi. Klaviatura hodisalari `KeyboardEvent.code`dan virtual tugma kodiga jadval bilan o’tkaziladi (`packages/ui-kit/src/vk.ts`).
6. Testlar: koordinata o’tkazish; `code` → `vk` jadvali (harflar, raqamlar, boshqaruv tugmalari); 10 soniyalik to’xtash; hodisa formatini tekshirish.

**Tekshiruv.**

- O’qituvchi VM’da bloknot ochib matn yoza oladi.
- “To’liq boshqarish”da o’quvchi sichqonchasi ishlamaydi; ko’rish oynasi yopilgach 10 soniya ichida yana ishlaydi.

### Stage 7.9 — Imtihon rejimi

**Maqsad:** imtihon davomida cheklovlar o’qituvchi kompyuteri uzilib qolsa ham saqlanadi.

1. “Imtihon rejimi” oynasi: ruxsat etilgan saytlar; ruxsat etilgan dasturlar (kuzatuv uchun); bloklanadigan dasturlar; davomiylik; ovozni o’chirish belgisi.
2. Boshlash: `Layer { mode: allowlist, allow, block_exe, sticky: true, duration_ms }` `guard.lesson.apply` bilan qo’llanadi (LAN’da). Sozlama shablon qilib saqlangan bo’lsa, internet orqali `template_id` bilan ham yoqiladi.
3. Boshlashdan oldin ilova nashr qilingan siyosatni tekshiradi: `lesson.may_allowlist` `false` bo’lsa imtihon boshlanmaydi va `exam.not_allowed` matni ko’rsatiladi (admin xona siyosatida “faqat shu saytlar” rejimiga ruxsat berishi kerak). Qo’llangandan keyin har kompyuterdan kelgan `effective.mode` tekshiriladi (2.5): `allowlist` bo’lmagan kompyuterning kartochkasi qizil bo’ladi va `exam.not_enforced` ogohlantirishi chiqadi.
4. Agent: `sticky` qatlam kuchda bo’lgan butun vaqt davomida helper’ga `clipboard.guard` `on` = `true` yuboriladi; helper har 1 soniyada buferni tozalaydi (`OpenClipboard`, `EmptyClipboard`). Qatlam o’chganda `on` = `false`.
5. Qoidabuzarlikni aniqlash o’qituvchi ilovasida: `status.active.exe` ruxsat etilgan dasturlar ro’yxatida ham, tizim ro’yxatida ham (`explorer.exe`, `linor-student-ui.exe`, `searchhost.exe`, `shellexperiencehost.exe`, `startmenuexperiencehost.exe`, `applicationframehost.exe`) bo’lmasa, kartochka qizil bo’ladi va “Qoidabuzarliklar” ro’yxatiga qator qo’shiladi (vaqt, o’quvchi, dastur, sarlavha).
6. Tugatish: `guard.lesson.clear`; xulosa oynasi (davomiylik, qoidabuzarliklar soni); ro’yxat `.xlsx`ga eksport qilinadi.
7. Testlar: `sticky` qatlam dars tugagach qolishi va `until_ms`da o’chishi; bufer qo’riqchisining yoqilishi va o’chishi; qoidabuzarlik aniqlash funksiyasi.

**Tekshiruv.**

- Imtihon paytida o’qituvchi ilovasi yopiladi: 5 daqiqadan keyin ham ruxsat etilmagan sayt ochilmaydi.
- Bir dasturdan nusxa olingan matn boshqasiga qo’yilmaydi.
- Ruxsat etilmagan dastur ochilganda kartochka 2 soniya ichida qizil bo’ladi.

### Stage 7.10 — Phase 7 dars sinovi

**Maqsad:** dars vositalarini to’liq dars jarayonida sinash.

1. `cargo xtask set-version 0.7.0`; paket tarqatiladi; ro’yxat va siyosat nashr etiladi.
2. Jadvaldagi sinovlar bajariladi, natijalar `docs/TESTLOG.md`ga yoziladi.
3. Haqiqiy sinfda ikkita dars: oddiy dars (fayl tarqatish, so’rovnoma, yig’ish) va imtihon.
4. `v0.7.0` tegi, `p7-ok` snapshot.

| Sinov | Kutilgan natija |
| --- | --- |
| 30 o’quvchi `seat` rejimida kiradi | 1 daqiqa ichida hamma kartochkada ism bor |
| 20 MB li fayl 12 kompyuterga | 1 daqiqa ichida, xatosiz |
| Ishlarni yig’ish | har o’quvchining fayllari o’z papkasida |
| Muzlatilgan kompyuter qayta yuklanadi | shaxsiy papkadagi fayllar joyida |
| So’rovnoma | javoblar soni kirgan o’quvchilar soniga teng |
| Masofadan boshqarish internet orqali | ishlaydi, kechikish 1 soniyadan kam |
| Imtihon, o’qituvchi kompyuteri o’chiriladi | cheklovlar belgilangan vaqtgacha saqlanadi |
| Davomat eksporti | qo’lda sanalgan ro’yxatga teng |
| O’quvchi topshiriq papkasini junction bilan himoyalangan papkaga yo’naltiradi | himoyalangan fayllar o’qilmaydi va yozilmaydi |
| Imtihon “faqat shu saytlar” rejimi taqiqlangan xonada boshlanadi | imtihon boshlanmaydi, sababi ko’rsatiladi |
| O’quvchi kirish oynasi yoki so’rovnoma paytida UI jarayonini o’chiradi | 3 soniya ichida oyna qaytadi |

## Phase 8 — Ko'p o'qituvchi va tarqatish

Bu Phase oxirida bir tashkilotda bir nechta o'qituvchi va yordamchi admin ishlaydi, kompyuterlar qisqa kod bilan ulanadi, dasturlar imzolangan va to'rt tilda, hujjatlari bilan `1.0.0` versiyasi chiqadi.

**Natija:** versiya `1.0.0`. **Kirish sharti:** Phase 7 dars sinovi o'tgan. `OPS` jadvaliga Phase 8 qatori (`agent.unpair`) qo'shiladi.

### Stage 8.1 — O'qituvchi qo'shish

**Maqsad:** admin boshqa o'qituvchiga ruxsatnoma beradi; o'qituvchi uni fayl bilan o'z ilovasiga yuklaydi.

1. Birinchi ishga tushirish ustasiga uchinchi tanlov qo'shiladi: "Ruxsatnoma bilan qo'shilish". Birinchi qadam: ism kiritiladi va `.lnrteacher` fayli saqlanadi (F.10). Ekranda shu faylni adminga berish kerakligi yozilgan; ilova keyingi ochilishda ham shu qadamda kutadi.
2. Ikkinchi qadam: `.lnrpermit` fayli yuklanadi. Tekshiruvlar: ruxsatnomaning `holder_pk` qiymati shu ilovaning `teacher_pk`siga teng; ruxsatnoma imzosi to'g'ri; har xona hujjatining `signer`i ruxsatnomaning `signer`iga teng va imzosi to'g'ri. Keyin `meta.org_pk`, `meta.org_name`, ruxsatnoma (`mine` = 1), xonalar va kompyuterlar (`active`) bazaga yoziladi.
3. Admin tomoni, Boshqaruvda "O'qituvchilar" varag'i: ruxsatnomalar jadvali (ism, rollar, xonalar, muddat, holat). "O'qituvchi qo'shish": `.lnrteacher` yuklanadi; ism va kalit kodi (ochiq kalitning birinchi 8 belgisi) ko'rsatiladi, admin uni o'qituvchi bilan og'zaki solishtiradi; xonalar (hammasi yoki tanlanganlari), rol (o'qituvchi yoki o'qituvchi va yordamchi admin), muddat (standart: hozir − 1 kun dan hozir + 365 kungacha) tanlanadi.
4. Ruxsatnoma tashkilot kaliti bilan imzolanadi va `.lnrpermit` fayli saqlanadi: ruxsatnoma, tanlangan xonalarning hujjatlari va shu xonalardagi `active` kompyuterlar ro'yxati. `audit`ga `permit_issue` yoziladi.
5. "Uzaytirish" yangi `serial` bilan yangi ruxsatnoma va yangi `.lnrpermit` beradi. O'qituvchi ilovasida sozlamalardagi "Ruxsatnomani yangilash" tugmasi faylni yuklaydi: ruxsatnoma almashtiriladi, xona va kompyuterlar qo'shiladi, shablonlar qayta imzolanadi (2.8 ning 5-pointi).
6. Yordamchi admin (rolida `admin` bor, lekin tashkilot kaliti yo'q ilova): Boshqaruv birinchi ochilganda mahalliy parol o'rnatiladi (Argon2id xeshi `meta.admin_pw`da). Unga to'rtta varaq ochiq: "Kompyuterlar", "Xona siyosati", "Muzlatish", "Yangilash". Hujjatlar o'qituvchi kaliti bilan imzolanadi, `chain` = o'z ruxsatnomasi (D.3 dagi admin imzosining 2-sharti). Qolgan varaqlar faqat tashkilot kaliti bor ilovada ko'rinadi.
7. Ikki admin bitta xona siyosatini tahrirlaganda. Nashr boshida (2.7 ning 6-pointi) ilova LAN'dagi istalgan onlayn kompyuterdan `policy.get` oladi. Undagi hujjat bizning `published_doc`dan farq qilsa va `serial`i mahalliy `published_serial`dan katta bo'lsa, `meta.policy_foreign_<room_id>` shu serialga ko’tariladi, nashr to’xtatiladi va `policy.changed_elsewhere` oynasi chiqadi: unda hujjatni imzolagan adminning ismi (ruxsatnomasidan; tashkilot kaliti imzolagan bo'lsa tashkilot nomi) va ikki tanlov turadi. “Ularnikini qabul qilish”: o'sha hujjat mahalliy nashr sifatida saqlanadi (`published_doc`, `published_serial`), qoralama undan qayta tuziladi; admin o’z o’zgarishini qayta kiritib nashr qiladi. “O’zimnikini nashr qilish”: 2.7 ning 6-pointi davom etadi; `serial` o'sha hujjatnikidan katta bo’ladi. Imzolovchining ruxsatnomasi bizda bekor qilingan bo'lsa, faqat ikkinchi tanlov ko'rsatiladi. 2.7 ning 7-pointidagi `policy.foreign` ogohlantirishining “Qayta nashr qilish” tugmasi ham shu oynani ochadi.
8. O'z ruxsatnomasining muddati 30 kundan kam qolgan bo'lsa, asosiy oynada ogohlantirish turadi. Ulanishda `unauthorized` va `msg` = `expired` kelsa, `error.permit_expired` matni ko'rsatiladi.
9. Testlar: ikkala fayl formati; yuklashdagi har tekshiruvning buzilgan holati; yordamchi admin imzolagan siyosat `check_admin_signed`dan o'tishi; `policy.get` orqali yangilanish.

**Tekshiruv.**

- Ikkinchi kompyuterdagi ilova ruxsatnoma bilan qo'shiladi va o'ziga berilgan xonada dars boshlaydi; berilmagan xona ko'rinmaydi.
- Yordamchi admin kompyuterni tasdiqlaydi va siyosat nashr qiladi; "O'qituvchilar" varag'i unda yo'q.

### Stage 8.2 — Ruxsatnomani bekor qilish

**Maqsad:** ishdan ketgan o'qituvchi yoki yo'qolgan noutbukning ruxsatnomasi kuchdan qoladi.

1. "Bekor qilish" tugmasi `permits.revoked` = 1 qiladi va `audit`ga `permit_revoke` yozadi. Shu zahoti yangi bekor qilish hujjati tuziladi (D.8 ning 2-qoidasi): `serial` = `meta.revocations_serial` + 1, `issued_ms` = hozir, `revoked` = `permits` jadvalidagi bekor qilingan ruxsatnomalarning serial’lari (3-pointdagi istisno bilan) va `meta.revocations_extra` ro’yxatidagi serial’lar (2-point). Hujjat tashkilot kaliti bilan imzolanadi va `meta.revocations_doc`ga, seriali `meta.revocations_serial`ga yoziladi; tugma Boshqaruv ichida bo’lgani uchun kalit shu paytda ochiq.
2. Sinxron. Bu vazifa har ilovada ishlaydi: tashkilot kaliti bor ilovada ham, yordamchi admin va oddiy o’qituvchi ilovasida ham, Boshqaruv yopiq bo’lsa ham. Shu tufayli hujjatni chiqargan ilova uni hamma kompyuterga o’zi yetkazishi shart emas: hujjat bitta kompyuterga tushsa, LAN’dagi boshqa ilovalar uni qolganlariga tarqatadi. Ilovadagi joriy hujjat `meta.revocations_doc`da, uning seriali `meta.revocations_serial`da turadi (hujjat yo’q bo’lsa 0). Har kompyuterda turgan serial `meta.revocations_sync`da saqlanadi (`{ "<agent_pk>": <serial> }`, yozuv yo’q bo’lsa 0); ulanish menejeri (1.9 ning 4-pointi) ulab turgan kompyuterlarda bu yozuv har `status.get` javobidagi `revocations_serial` bilan yangilanadi. Fon vazifasi har 30 soniyada ilova bazasidagi barcha xonalarning LAN’da onlayn bo’lgan har `active` kompyuterini ko’rib chiqadi. Ish `linor/session/1` orqali bajariladi: ulanish menejerining ulanishi bo’lsa o’shanda, bo’lmasa vaqtinchalik ulanish ochiladi va ish tugagach yopiladi. Kompyuterdagi serial biznikidan katta bo’lsa: `revocations.get` (`have` = bizning serial); kelgan hujjat tekshiriladi (`kind` `revocations`, `signer` `meta.org_pk`ga teng, imzo to’g’ri, `serial` biznikidan katta) va o’tsa `meta.revocations_doc` hamda `meta.revocations_serial`ga yoziladi. Kichik bo’lsa: `revocations.put` (bizning hujjat); muvaffaqiyatda yozuv bizning serialga, `conflict`da xatodagi `stored_serial`ga tenglashtiriladi. Teng bo’lsa hech narsa qilinmaydi. Kelgan hujjat tekshiruvdan o’tmasa yoki boshqa xato kodi qaytsa, sabab logga yoziladi va bizning serial o’zgarmaguncha bu kompyuterga qayta murojaat qilinmaydi; tarmoq xatosi va `busy`da keyingi siklda qayta uriniladi. Internet orqali ulangan kompyuterlar (`via` = `Net`) ko’rib chiqilmaydi: ikkala buyruq faqat LAN’da ishlaydi. Tashkilot kaliti bor ilova yangi hujjatni qabul qilganda qo’shimcha ish bajaradi: hujjatdagi har serial `permits` jadvalida bo’lsa `revoked` = 1 qilinadi, jadvalda bo’lmasa `meta.revocations_extra` ro’yxatiga qo’shiladi (ilova zaxiradan tiklangan bo’lsa shunday bo’ladi; bu serial’lar keyingi hujjatlarga ham kiritiladi, 1-point). Shundan keyin `permits`dagi bekor qilingan (3-pointdagi istisnodan tashqari) biror serial qabul qilingan hujjatda bo’lmasa, yangi hujjat kerak: Boshqaruv ochiq bo’lsa u 1-pointdagi kabi darhol chiqariladi, aks holda asosiy oynada `revocations.stale` ogohlantirishi turadi va undagi “Qayta chiqarish” tugmasi Boshqaruv parolini so’rab, hujjatni chiqaradi. “O’qituvchilar” varag’ida bekor qilish hali yetib bormagan kompyuterlar soni va ro’yxati ko'rsatiladi (`meta.revocations_sync` bo’yicha) va eslatma turadi: bekor qilish kompyuterga faqat LAN orqali yetadi, uni LAN’dagi istalgan Linor Teacher ilovasi yetkazadi.
3. Muddati tugaganiga 24 soatdan ko'p bo'lgan ruxsatnomalar `revoked` ro'yxatiga kiritilmaydi.
4. Yordamchi admin bekor qilishga ta’sir qila olmaydi: bekor qilish hujjatini faqat tashkilot kaliti imzolaydi, agentdagi to’plam faqat o’sadi va siyosat nashri unga tegmaydi (D.8); uning ilovasi hujjatni boshqa ilovalar kabi faqat uzatadi. Ilova tomoni: 2.7 ning 7-pointidagi `policy.foreign` ogohlantirishida hujjatni imzolagan admin nomi ko’rsatiladi; imzolovchining ruxsatnomasi bizda bekor qilingan bo’lsa, ogohlantirish qizil bo’ladi va tashkilot kaliti bilan qayta nashr qilish taklif etiladi. “Bizda bekor qilingan” degani: ruxsatnomaning seriali `meta.revocations_doc`dagi `revoked` ichida bor yoki `permits` jadvalida `revoked` = 1. 8.1 ning 7-pointidagi shart ham shunday tekshiriladi.
5. “O’qituvchilar” varag’ida “O’z ruxsatnomamni qayta chiqarish” tugmasi bor: tashkilot kaliti bilan shu ilovaning kaliti uchun yangi `serial`li ruxsatnoma imzolanadi va eskisi bekor qilinganlar qatoriga qo’shiladi (1-pointdagi kabi yangi bekor qilish hujjati bilan). Egasining ruxsatnomasi adashib bekor qilingan bo’lsa, shu yo’l bilan tiklanadi.
6. Testlar: bekor qilishdan keyin `meta.revocations_serial` 1 ga oshadi va hujjat imzosi to’g’ri; muddati o'tganlar ro'yxatdan chiqadi; `meta.revocations_extra`dagi serial’lar yangi hujjatga kiradi. Sinxron soxta agentlar bilan: seriali kichik kompyuterga hujjat yuboriladi; seriali katta kompyuterdan hujjat olinadi va keyingi siklda qolgan kompyuterlarga yuboriladi; imzosi noto’g’ri hujjat qabul qilinmaydi; `conflict` va rad javobi; tashkilot kaliti yo’q ilova ham shu ishni bajaradi. Tashkilot kaliti bor ilovada: qabul qilingan hujjatdan `permits.revoked` va `meta.revocations_extra` to’ldiriladi; mahalliy bekor qilingan serial hujjatda bo’lmasa, Boshqaruv yopiq paytda `revocations.stale` chiqadi. Bekor qilingan ruxsatnomali ulanish agentda 60 soniya ichida yopiladi.

**Tekshiruv.**

- Bekor qilingan o'qituvchining ilovasi 2 daqiqa ichida kompyuterlarga ulana olmay qoladi va tushunarli xato matnini ko'rsatadi.
- Uzatish sinovi: tashkilot egasining ilovasi faqat bitta kompyuter yoqiq paytda ruxsatnomani bekor qiladi va yopiladi. Keyin ikkinchi kompyuter yoqiladi va boshqa o’qituvchining ilovasi shu xonani ochadi: 2 daqiqa ichida ikkinchi kompyuterning `status.get` javobidagi `revocations_serial` birinchisiniki bilan tenglashadi.

### Stage 8.3 — Xona bandligi va majburiy egallash

**Maqsad:** ikki o'qituvchi bir xonani baravar boshqara olmaydi; admin zarur bo'lsa xonani oladi.

1. Xona band bo'lganda (1.9 ning 11-pointi) `admin` roli bor foydalanuvchida "Majburiy egallash" tugmasi ko'rinadi. Tasdiqdan keyin har kompyuterga `lesson.claim` `force` = `true` bilan yuboriladi; `audit`ga `lesson_force` yoziladi.
2. Avvalgi egasining ilovasi `lesson.renew`ga `not_owner` yoki `busy` javobini olganda: yangilash sikli to'xtaydi, kerakli holat tozalanadi, `lessons.ended_ms` yoziladi va `lesson.taken_over` matni yangi egasining ismi bilan ko'rsatiladi.
3. Agentda egallash paytida avvalgi darsning `sticky` bo'lmagan qatlami, qulfi, namoyishi va ekran oqimlari `end_lesson(takeover)` orqali tozalanadi.
4. Testlar: ikki soxta o'qituvchi bilan to'liq oqim (egallash, band, majburiy egallash, avvalgi egasining tozalanishi).

**Tekshiruv.**

- Birinchi o'qituvchi dars o'tayotganda ikkinchisida xona band ko'rinadi va boshqaruv tugmalari o'chiq.
- Admin majburiy egallagach, birinchi o'qituvchida 30 soniya ichida xabar chiqadi.

### Stage 8.4 — Kod bilan ulash

**Maqsad:** o'quvchi kompyuterini xonaga fayl tashimasdan, 8 belgili kod bilan ulash.

1. Kod: `ABCDEFGHJKLMNPQRSTUVWXYZ23456789` alifbosidan 8 ta tasodifiy belgi, ekranda `XXXX-XXXX` ko'rinishida. Kalit hosil qilish: Argon2id (B.6 dagi PIN parametrlari), parol = kod (chiziqchasiz, katta harfda), tuz = javobdagi `salt`.
2. Boshqaruv, "Kompyuterlar" varag'ida "Kod bilan ulash": xona tanlanadi; kod yaratiladi va 10 daqiqalik sanoq bilan ko'rsatiladi. Shu vaqt davomida ilova UDP `0.0.0.0:47802`ni tinglaydi; port band bo'lsa `pair.port_busy` matni ko'rsatiladi.
3. So'rov (o'quvchi tomoni): `{"t":"linor-pair-req","v":1,"nonce":"<16 hex>","agent_pk":"<hex>"}`. Har 2 soniyada, 2 daqiqa davomida `255.255.255.255:47802`ga va har interfeysning yo'naltirilgan broadcast manziliga yuboriladi.
4. Javob (o'qituvchi tomoni, so'rov kelgan manzilga): `{"t":"linor-pair-res","v":1,"nonce":"<o'sha>","salt":"<32 hex>","aead_nonce":"<48 hex>","ct":"<base64>"}`. `ct` — xona hujjati JSON matnining XChaCha20-Poly1305 bilan shifrlangani; qo'shimcha ma'lumot: ASCII `linor-pair-v1` va undan keyin so'rovdagi `nonce` baytlari.
5. Bu ikki xabar uchun hajm chegarasi 1400 bayt. Javob bundan katta chiqsa, kod oynasi ochilmaydi va `pair.names_too_long` matni ko'rsatiladi. Bitta manba manzilga sekundiga bittadan ortiq javob berilmaydi; bitta kod davomida jami 200 tadan ortiq javob berilmaydi.
6. O'rnatuvchiga `pair` buyrug'i va `install --pair` bayrog'i qo'shiladi: kod so'raladi; so'rovlar vaqtinchalik portdan yuboriladi va javob o'sha portda kutiladi. Har javob uchun kalit hosil qilinadi va shifr ochiladi; ochilmasa javob tashlab yuboriladi. Ochilgan hujjat 1.7 ning 5-pointidagidek tekshiriladi, `room.json` yoziladi, service qayta ishga tushiriladi va xona nomi chop etiladi.
7. 2 daqiqada to'g'ri javob kelmasa `setup.pair_failed` matni chiqadi va chiqish kodi 7.
8. Kompyuter shundan keyin odatdagidek `pending` bo'lib ko'rinadi va admin tasdig'ini kutadi.
9. Testlar: kod alifbosi; shifrlash va ochish aylanishi; noto'g'ri kod bilan ochilmasligi; hajm chegarasi; javob tezligi chegarasi.

**Tekshiruv.**

- Toza VM'da `install --pair` bilan kod kiritiladi: 10 soniya ichida xona nomi chiqadi va kompyuter "Kompyuterlar" varag'ida `pending`.
- Noto'g'ri kod bilan 2 daqiqadan keyin chiqish kodi 7.
- 10 daqiqadan keyin eski kod ishlamaydi.

### Stage 8.5 — Kompyuterni chiqarish, almashtirish va klonlash

**Maqsad:** kompyuterlar parkini kundalik boshqarish holatlari.

1. `agent.unpair`: `state\` ichidan `room.json`, `membership.json`, `policy_base.json`, `policy_lesson.json`, `roster.json`, `templates\` va `lists\` o'chiriladi; `guard_dns_restore` chaqiriladi; Phase 2 va 5 da `ensure_state()` qo'ygan firewall qoidalari va brauzer siyosatlari olib tashlanadi; agent 75 kod bilan tugaydi va `unpaired` holatda qayta ishga tushadi. `identity.key` va loglar qoladi.
2. "Kompyuterlar" varag'idagi "Ro'yxatdan olib tashlash" endi kompyuter LAN'da onlayn bo'lsa avval `agent.unpair` yuboradi; oflayn bo'lsa faqat bazada `removed` qiladi va ogohlantiradi.
3. Kompyuterni boshqa xonaga ko'chirish: o'sha kompyuterda `import-room` yoki `pair` boshqa xona bilan bajariladi (1.7 ning 5-pointidagi qoida); kompyuter yangi xonada `pending` bo'ladi, eski yozuv `removed` qilinadi.
4. O'rnatuvchiga `prepare-image` buyrug'i qo'shiladi: muzlatish yoqiq bo'lsa 6 kod bilan to'xtaydi. Aks holda service to'xtatiladi; `state\identity.key`, `state\membership.json`, `state\policy_base.json`, `state\policy_lesson.json`, `state\counters.json`, `db\`, `logs\`, `tmp\` ichidagilari o'chiriladi; `room.json` qoladi. Oxirida `setup.image_ready` matni chiqadi: endi kompyuterni o'chirib, disk obrazini olish mumkin.
5. Obrazdan tiklangan har kompyuter birinchi yuklashda yangi kalit yaratadi va `pending` bo'lib ko'rinadi; admin "Hammasini tasdiqlash" bilan nom beradi.
6. Testlar: `agent.unpair`dan keyingi fayllar holati; `prepare-image` o'chiradigan va qoldiradigan fayllar ro'yxati.

**Tekshiruv.**

- `prepare-image`dan keyin klonlangan ikki VM ikki xil kompyuter kodi bilan `pending` bo'lib chiqadi.
- Chiqarilgan kompyuterda internet cheklovsiz ishlaydi va DNS sozlamasi asl holatida.

### Stage 8.6 — Imzolash va o'rnatuvchilar

**Maqsad:** dasturlar Windows ogohlantirishlarisiz o'rnatiladi.

1. Odam kod imzolash sertifikatini oladi va xavfsiz saqlaydi.
2. C.4 ga qo'shimcha: `cargo xtask sign <fayllar>`: `signtool.exe sign /fd SHA256 /td SHA256 /tr <vaqt belgisi serveri>` buyrug'ini `LINOR_SIGN_CERT` muhit o'zgaruvchisidagi sertifikat bilan bajaradi. O'zgaruvchi berilgan bo'lsa, `package-student`, `package-update` va `package-teacher` har `.exe` faylni imzolaydi; `package-update`da imzolash manifest xeshlari hisoblanishidan oldin bajariladi.
3. O'qituvchi o'rnatuvchisi (Tauri NSIS): butun kompyuter uchun o'rnatiladi. O'rnatish ilgagi (`installerHooks`) firewall qoidasini qo'shadi: `netsh advfirewall firewall add rule name="Linor Teacher" dir=in action=allow program="<o'rnatilgan yo'l>\linor-teacher.exe" protocol=UDP`; o'chirish ilgagi uni olib tashlaydi.
4. O'quvchi o'rnatuvchisi: `--quiet` rejimida hech narsa so'ramaydi; har ishga tushishda `C:\ProgramData\Linor\setup.log`ga yozadi; `help` buyrug'i hamma buyruq va chiqish kodlarini chop etadi.
5. Belgi: odam 1024x1024 o'lchamli rasm beradi; `cargo tauri icon` ikkala ilova uchun belgilarni yaratadi.
6. `diag` buyrug'i (o'quvchi o'rnatuvchisida) va "Diagnostika faylini saqlash" tugmasi (o'qituvchi ilovasi sozlamalarida): loglar, versiyalar va holat xulosasi bitta zip faylga yig'iladi. Kalit fayllari va baza zip'ga kiritilmaydi.
7. Testlar: imzolash buyrug'ining to'g'ri parametrlar tuzishi (haqiqiy imzolashsiz); `diag` arxivida kalit fayllari yo'qligi.

**Tekshiruv.**

- Imzolangan o'rnatuvchilar toza Windows'da "noma'lum nashriyotchi" ogohlantirishisiz ishga tushadi.
- O'qituvchi ilovasi o'rnatilgach kod bilan ulash firewall so'rovisiz ishlaydi.

### Stage 8.7 — To'liq zaxira va ilovani ko'chirish

**Maqsad:** admin kompyuteri almashganda hech narsa yo'qolmaydi.

1. Zaxira fayliga (`.lnrkey`) yangi ixtiyoriy maydonlar qo'shiladi: `permits` (berilgan ruxsatnomalar), `policies` (qoralama va nashr qilingan hujjatlar), `templates`, `students`, `seats`, `roster_doc`, `settings`. Loglar, kategoriya fayllari va `teacher_key.bin` kiritilmaydi.
2. Tiklash ustasi (1.8 ning 8-pointi) shu maydonlarni ham bazaga yozadi. Tiklashdan keyin so'raladi: eski kompyuter yo'qolganmi; "ha" bo'lsa eski o'z ruxsatnomasi bekor qilinadi (8.2).
3. Oxirgi zaxiradan 30 kun o'tgan yoki zaxira eskirgan bo'lsa (1.8 ning 12-pointi), ogohlantirish turadi.
4. Testlar: hamma jadvallar bilan zaxira va tiklash aylanishi; eski formatdagi (faqat Phase 1 maydonlari) faylni tiklash.

**Tekshiruv.**

- Boshqa kompyuterda zaxiradan tiklangan ilova xonalar, siyosatlar, o'quvchilar va shablonlarni ko'rsatadi va kompyuterlarga ulanadi.

### Stage 8.8 — Tarjimalar

**Maqsad:** to'rt tilning hammasi to'liq va tekshirilgan.

1. `cargo xtask translit`: `uz-Latn.json`dan `uz-Cyrl.json` yasaydi. Qoidalar jadvali kodda: `o'` → `ў`, `g'` → `ғ`, `sh` → `ш`, `ch` → `ч`, `yo` → `ё`, `yu` → `ю`, `ya` → `я`, so'z boshidagi `ye` → `е`, so'z boshidagi `e` → `э`, tutuq belgisi → `ъ`, qolgan harflar birma-bir. `{{...}}` ichidagi nomlar va `locales/translit-keep.json`dagi so'zlar (masalan `Linor`, `LAN`, `DNS`, `PIN`) o'zgarmaydi. `locales/translit-exceptions.json` alohida so'zlarning tayyor shaklini beradi.
2. Tutuq belgisi variantlari. `uz-Latn.json`da faqat ASCII apostrofi (U+0027) ishlatiladi; buni F.6 ning 8-bandidagi test tekshiradi. `translit` esa kirishda U+2019, U+2018, U+02BB, U+02BC va U+0060 belgilarini ASCII apostrofi bilan bir xil qabul qiladi (`translit-exceptions.json` va boshqa manbadan ko’chirilgan matnlar uchun).
3. `ru.json`: model hamma kalitni rus tiliga tarjima qiladi; odam ko'rib chiqadi.
4. `kaa.json`: tarjimani odam (qoraqalpoq tilini biladigan tarjimon) beradi. Tarjima bo'lmasa `kaa` til tanlovidan vaqtincha olib tashlanadi va bu `docs/DECISIONS.md`ga yoziladi.
5. Til tanlash: o'qituvchi ilovasida sozlamalarda; o'quvchi tomonida asosiy siyosatdagi `lang`dan (UI, qulflash ekrani, blok sahifasi).
6. Testlar: F.6 ning 8-bandi; har kalitda `{{...}}` o'zgaruvchilari to'plami hamma tilda bir xil; tarjima uzunligi manba matnning 1.6 baravaridan oshgan kalitlar ro'yxati chiqariladi (xato emas, ko'rib chiqish uchun).
7. Odam har tilda asosiy oynalarni ko'zdan kechiradi; sig'magan matnlar qisqartiriladi.

**Tekshiruv.**

- Har to'rt tilda ikkala ilova, qulflash ekrani va blok sahifasi to'g'ri matn ko'rsatadi; kalit nomi ko'rinib qolgan joy yo'q.

### Stage 8.9 — Hujjatlar va maxfiylik

**Maqsad:** maktab dasturni yo'riqnomaga qarab o'zi o'rnata oladi; kuzatuv ochiq e'lon qilinadi.

1. `docs/manual/admin.md`: tayyorgarlik (Windows nashri, `Student` akkaunti, avtologon, BIOS paroli); o'rnatish tartibi (o'qituvchi ilovasi, xona paketi yoki kod, kompyuterlar, tasdiqlash, birinchi siyosat, bitta kompyuterda sinov, oxirida muzlatish); yangilash; zaxira; nosozliklar.
2. `docs/manual/teacher.md`: dars boshlash, qulflash, ekranlar, namoyish, internet paneli, shablonlar, fayllar, so'rovnoma, imtihon, masofaviy dars.
3. `docs/manual/troubleshooting.md`: kompyuter oflayn; kompyuterlar umuman ko’rinmayapti (boshqa subnet yoki VLAN: manzil bo’yicha qidirish, 1.9; Wi-Fi’da mijozlar bir-biridan ajratilgan: simli ulanish yoki ajratishni o’chirish; ichki tarmoq boshqa manzillarni ishlatadi: `set-lan-ranges`, 1.7); xona band; saytlar ochilmayapti; muzlatilgan kompyuterda fayl yo'qoldi; disk to’lib qoldi; ruxsatnoma muddati tugagan. Har biri uchun tekshirish qadamlari.
4. `docs/privacy/notice.md`: o'quvchi va ota-onalarga yozma xabar namunasi: nima yig'iladi (sayt nomlari, dastur nomlari, dars paytidagi ekran tasviri); nima yig'ilmaydi (klaviatura bosishlari, parollar, mikrofon, kamera); loglar qancha saqlanadi va kim ko'radi.
5. C.4 ga qo'shimcha: `cargo xtask licenses` `cargo metadata` asosida `THIRD_PARTY.md` yaratadi. Ikkala ilovaning "Dastur haqida" oynasida versiya va shu faylga havola turadi.
6. `docs/RELEASE.md`: reliz tartibi (versiya, yig'ish, imzolash, sinov, teg, fayllar ro'yxati).

**Tekshiruv.**

- Tizimni ilgari ko'rmagan odam faqat `admin.md`ga qarab bitta xonani o'rnatadi; qiynalgan joylari yozib olinadi va yo'riqnoma tuzatiladi.

### Stage 8.10 — Yakuniy sinov va 1.0.0

**Maqsad:** mahsulot haqiqiy maktabda barqaror ishlashini tasdiqlash.

1. `1.0.0-rc.1` versiyasi yig'iladi. Phase 1–7 dars sinovlarining hamma jadvali shu versiyada qayta bajariladi.
2. `0.7.0`dan `.lnrpkg` orqali yangilanish va toza o'rnatish alohida sinaladi.
3. Tajriba: bitta maktab sinfida (kamida 20 ta kompyuter, kamida 3 nafar o'qituvchi) ikki hafta kundalik ishlatiladi. Har kuni muammolar `docs/TESTLOG.md`ga yoziladi.
4. Chiqish shartlari: ketma-ket 5 o'quv kunida jiddiy nosozlik yo'q; quyidagi jadvaldagi hamma o'lchov bajarilgan.
5. `cargo xtask set-version 1.0.0`, `v1.0.0` tegi. Reliz fayllari: o'quvchi o'rnatuvchisi, `.lnrpkg`, o'qituvchi o'rnatuvchisi, do'konlardagi kengaytma versiyasi, `deploy/relay/`, yo'riqnomalar.

| O'lchov | Talab |
| --- | --- |
| 12 kompyuterga namoyish kechikishi | 1 soniyadan kam |
| Qulflash va xabar | 1 soniya ichida |
| Internet yo'q paytda blok va log | ishlashda davom etadi |
| Agentning bo'sh holatdagi sarfi | 150 MB dan kam xotira, 2% dan kam protsessor |
| Muzlatilgan kompyuter qayta yuklanadi | asl holatga qaytadi; loglar va sozlamalar saqlanadi |
| `youtube.com` ochiq, `youtube.com/shorts` blokda | bajariladi |
| Masofaviy dars | qulflash 2 soniya ichida; doimiy sozlamalar rad etiladi |
| Ikki hafta ishlatish | agent yoki ilova nosozligi sababli bironta dars uzilmagan |

## Z. Rejadan tashqari ishlar va lug’at

Bu bo’lim rejaning chegarasini belgilaydi: ijrochi model quyidagi ro’yxatlardagi ishlarni o’z tashabbusi bilan boshlamaydi.

### Z.1 Phase’lar xulosasi

| Phase | Versiya | Foydalanuvchi oladigan natija |
| --- | --- | --- |
| 0 | — | texnik sinovlar hisoboti va zaxira yo’llar jadvali |
| 1 | `0.1.0` | tashkilot, xona, kompyuterlarni tasdiqlash; LAN’da qulflash, xabar, o’chirish |
| 2 | `0.2.0` | internet qoidalari: asosiy siyosat va dars qatlami, xavfsiz qidiruv, jurnal |
| 3 | `0.3.0` | LAN orqali yangilash; muzlatish |
| 4 | `0.4.0` | kichik ekranlar, bitta ekranni kuzatish, namoyish |
| 5 | `0.5.0` | kengaytma, yo’l bo’yicha blok, kategoriyalar, dasturlar nazorati, hisobotlar |
| 6 | `0.6.0` | masofaviy dars: rele, tarqatuvchi, ovoz |
| 7 | `0.7.0` | o’quvchi kirishi, fayllar, so’rovnoma, masofadan boshqarish, imtihon rejimi |
| 8 | `1.0.0` | ko’p o’qituvchi, kod bilan ulash, imzolash, tarjimalar, hujjatlar |

Har Phase oldingisi ustiga quriladi va o’zi mustaqil foydali mahsulot beradi. Istalgan Phase’dan keyin to’xtab, mahsulotni ishlatish mumkin.

### Z.2 Odam bajaradigan ishlar

| Qachon | Ish |
| --- | --- |
| Stage 0.1 | vositalarni o’rnatish, ikkita virtual mashina tayyorlash |
| Stage 0.5, 0.6 | haqiqiy sinf kompyuterida o’lchov; UWF sinovini bajarish |
| Stage 2.1 | Google domenlari faylini yuklab olish |
| Stage 3.1 | reliz kalitini yaratish, repozitoriydan tashqarida saqlash va zaxiralash |
| Stage 5.1 | do’kon akkauntlarini ochish, kengaytmani yuborish, maxfiylik matnini joylash |
| Stage 5.4 | katta kategoriya ro’yxatlarini yuklab olish; ichki ro’yxatlarni ko’rib chiqish |
| Stage 5.6 | AppLocker sinovini bajarish |
| Stage 6.1 | server va domen olish, releni o’rnatish, mavjudlik tekshiruvini ulash |
| Stage 8.6 | kod imzolash sertifikati va dastur belgisi |
| Stage 8.8 | rus tarjimasini ko’rib chiqish; qoraqalpoq tarjimasini topish |
| Stage 8.9, 8.10 | yo’riqnomani begona odamda sinash; tajriba maktabi |
| Har Stage | “Tekshiruv” bandlarini bajarib, natijani `docs/TESTLOG.md`ga yozish |
| Har Phase | dars sinovini o’tkazish va keyingi Phase’ga ruxsat berish |

### Z.3 Rejadan tashqari ishlar

Bu ishlar ataylab rejaga kiritilmagan. Ular `1.0.0`dan keyin alohida reja bilan ko’rib chiqiladi.

- **Ekran:** DXGI Desktop Duplication bilan olish; video kodek (H.264) va apparat kodlash; bir nechta monitor; qoidabuzarlikda skrinshot saqlash.
- **Aloqa:** o’quvchi mikrofoni va kamerasi, ikki tomonlama ovoz, matnli suhbat; o’quvchidan skrinshotli “nosozlik” xabari.
- **Fayllar:** shaxsiy papkaning kompyuterlar orasida ko’chib yurishi; har o’quvchiga alohida Windows akkaunti.
- **Boshqaruv:** jihozlar va dasturlar inventari; dasturlarni masofadan o’rnatish; masofaviy buyruq satri; rejali o’chirish va Wake-on-LAN; dars jadvali bilan bog’lash.
- **Yangilash:** o’qituvchi ilovasining va launcher’ning o’zini o’zi yangilashi.
- **Tarmoq:** markaziy server yoki bulut paneli; bir nechta maktabni bitta joydan boshqarish; relega kirishni cheklash.
- **Brauzerlar:** Firefox kengaytmasi; boshqa kengaytmalarga ruxsat ro’yxati.
- **Platformalar:** Windows 10; macOS, Linux va ChromeOS agentlari; uy kompyuterlari; o’qituvchi uchun mobil ilova; Telegram bildirishnomalari.
- **Keyinga qoldirilgan mustahkamlashlar:** namoyishni LAN’da bitta umumiy oqim (multicast) bilan uzatish; saqlanadigan papkaga qat’iy kvota (masalan hajmi cheklangan virtual disk); `pin` rejimida kirmasdan kompyuterdan foydalanishni to’liq to’sish.

### Z.4 Hech qachon qilinmaydigan ishlar

Bu cheklovlar loyihaning asosiy shartlari; hech bir Phase yoki kelajakdagi reja ularni bekor qilmaydi.

1. O’z kernel drayveri yozilmaydi.
2. HTTPS trafigi ochib o’qilmaydi (MITM yo’q).
3. Klaviatura bosishlari, parollar va bufer mazmuni yig’ilmaydi.
4. URL’ning so’rov qismi (`?` dan keyingisi) logga yozilmaydi.
5. Ekran tasviri doimiy saqlanmaydi; kichik ekranlar va ko’rish faqat dars paytida, jonli uzatiladi.
6. Kuzatuv yashirin bo’lmaydi: tray belgisi har doim ko’rinadi va kuzatuv paytida rangini o’zgartiradi; o’quvchi va ota-onalarga yozma xabar beriladi.
7. Maxfiy kalitlar kodda, logda va tarmoqda ochiq ko’rinishda bo’lmaydi.
8. Agent faqat tashkilot kaliti zanjiri bilan tasdiqlangan buyruqni bajaradi; yangi kompyuter faqat admin tasdig’idan keyin ishlaydi.
9. Doimiy sozlamalar internet orqali o’zgartirilmaydi.
10. WebView SYSTEM huquqi bilan ishga tushirilmaydi.

### Z.5 Lug’at

| Atama | Ma’nosi |
| --- | --- |
| Agent | o’quvchi kompyuterida SYSTEM nomidan ishlaydigan asosiy jarayon (`linor-agent.exe`) |
| Launcher | Windows service; agentni ishga tushiradi, kuzatadi va nosoz versiyadan qaytaradi |
| Helper | foydalanuvchi sessiyasida SYSTEM huquqi bilan ishlaydigan jarayon: qulf, ekran olish, kiritish |
| O’quvchi UI | foydalanuvchi huquqi bilan ishlaydigan oynali qism: tray, xabarlar, namoyish, kirish |
| Boshqaruv | o’qituvchi ilovasining parol bilan yopilgan admin bo’limi; faqat LAN’da ishlaydi |
| Tashkilot kaliti | ishonch zanjirining ildizi; ruxsatnoma, xona va siyosatni imzolaydi |
| Ruxsatnoma | tashkilot kaliti imzolagan hujjat: kim, qaysi rol bilan, qaysi xonalarda, qachongacha |
| A’zolik | admin imzolagan hujjat: shu kompyuter shu xonaga qabul qilingan |
| Xona paketi | `.lnrroom` fayli; kompyuterni tashkilot va xonaga bog’laydi |
| Kompyuter kodi | agent ochiq kalitining birinchi 8 belgisi; tasdiqlashda solishtirish uchun |
| Dars | xonani bitta o’qituvchiga vaqtincha biriktirish; muddati yangilab turiladi |
| Band | xonada boshqa o’qituvchining darsi faol |
| Asosiy siyosat | admin imzolagan doimiy xona sozlamalari |
| Dars qatlami | o’qituvchining dars davomidagi vaqtinchalik qoidalari |
| Shablon | oldindan saqlangan va agentlarga tarqatilgan dars qatlami; internet orqali ham yoqiladi |
| Qat’iy blok, yumshoq blok | birinchisini dars qatlami ocha olmaydi, ikkinchisini (ruxsat bo’lsa) ochadi |
| Kerakli holat | o’qituvchi ilovasidagi `DesiredState`; qayta ulangan kompyuterga o’zi qo’llanadi |
| `ensure_state()` | agentning tizim holatini takror-takror to’g’rilab turadigan funksiyasi |
| Muzlatish, eritish | UWF filtrini yoqish va o’chirish |
| Overlay | muzlatilgan holatda o’zgarishlar yoziladigan vaqtinchalik joy |
| Saqlanadigan papka | `C:\LinorData`; muzlatishdan istisno qilingan o’quvchi papkasi |
| LAN yo’li, internet yo’li | `ep_lan` orqali to’g’ridan-to’g’ri ulanish; `ep_net` va rele orqali ulanish |
| Rele | Linor Relay; internet yo’lida shifrlangan paketlarni uzatadigan server |
| Tarqatuvchi | masofaviy namoyishni xona ichida LAN orqali tarqatadigan agent |
| Sinov dasturi | Phase 0 dagi `spikes/` ichidagi tajriba kodi; mahsulotga ko’chirilmaydi |
| Tekshiruv | har Stage oxiridagi, odam bajaradigan sinov bandlari |
| Dars sinovi | har Phase oxiridagi, haqiqiy sharoitdagi sinov |
| To’siq | rejada javobi yo’q holat; `docs/BLOCKERS.md`ga yoziladi va ish to’xtaydi |
