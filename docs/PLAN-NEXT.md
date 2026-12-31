# Linor: keyingi ishlar rejasi (Phase 9–13)

2026-12-31. Bu hujjat `docs/PLAN.md`ning davomi. Unda ikkita yangi imkoniyat bor:

1. **Dasturlarni masofadan boshqarish.** Admin bir nechta kompyuterga birdan dastur o'rnatadi, yangilaydi yoki o'chiradi.
2. **O'quvchi cheklovlari.** Fon rasmi, Windows sozlamalari va dastur o'rnatish yopiladi. Dastur vaqtinchalik kod bilan
   o'rnatiladi. O'qituvchi xonasiga fon rasmi qo'yadi.

| Phase | Natija | Nimaga bog'liq |
| --- | --- | --- |
| 9 | Taxminlar haqiqiy Windows 11'da tekshirilgan | sinov kompyuteri |
| 10 | Dasturlarni masofadan o'rnatish, yangilash, o'chirish | 9.2 |
| 11 | O'quvchi cheklovlari va fon rasmi | 9.3, 9.4 |
| 12 | Vaqtinchalik kod bilan o'rnatish | 10.3, 11.4 |
| 13 | Hujjatlar, xavfsizlik, dars sinovi | 10, 11, 12 |

Phase 10 va 11 bir-biriga bog'liq emas. Tavsiya etilgan tartib: 9, 10, 11, 12, 13.

**Holat (2026-12-31).** Phase 10–13 ning kodi, testlari va hujjatlari yozilgan (`next-phases` shoxchasi), yangi oynalar dizaynini
foydalanuvchi tasdiqlagan. Odam va haqiqiy kompyuter kerak bo'lgan qismi bajarilmagan: 9.2–9.5, hamma "Tekshiruv" ro'yxatlari,
13.3 ning 3 va 4-bandlari. Ular `docs/BLOCKERS.md`da, B-12.

## A. Qoidalar

1. `docs/PLAN.md`ning A bo'limi (ish tartibi, kod qoidalari, xavfsizlik) to'liq amal qiladi: bitta Point, bitta commit,
   `P<phase>.S<stage>.<point>: <inglizcha tavsif>`; har Point'dan keyin `scripts/check.ps1 -Fast`, har Stage oxirida
   `scripts/check.ps1`.
2. `docs/PLAN.md` bilan farq faqat shu yerda sanab o'tilgan:
   - Z.3 dagi "dasturlar inventari" va "dasturlarni masofadan o'rnatish" endi rejada. Z.3 ning qolgan bandlari o'zgarmaydi.
   - B.1 ning 8-bandi: doimiy sozlamani faqat admin o'zgartiradi. Yagona istisno fon rasmi, uni dars egasi ham qo'yadi (11.6).
3. Z.4 dagi taqiqlar o'z kuchida. Ayniqsa: kalit kiritish va parollar yig'ilmaydi, doimiy ishlar internet orqali bajarilmaydi.
4. "Tekshiruv" bandlarini odam bajaradi, natijasi `docs/TESTLOG.md`ga yoziladi. Model natijani o'zi yozmaydi.
5. Yangi oyna kodidan oldin uning ko'rinishi dizayn kanvasida chiziladi va foydalanuvchi tasdiqlaydi.
6. Yangi matnlar `locales/uz-Latn.json` va `ru.json`ga yoziladi, keyin `cargo xtask translit`. Rust turlari o'zgarsa
   `cargo xtask gen-ts`. Yangi Tauri buyrug'i `main.rs`, `capabilities/default.json` va `api.ts`ga birga qo'shiladi.

### Boshlash sharti

Redizayn 2026-12-31 da commit qilingan (`94e685d`) va shu rejadagi fayllarning ko'piga tegadi (`proto.rs`, `consts.rs`, `db.rs`,
`commands.rs`, `Rail.tsx`, locales). 10.1 dan oldin: `scripts/check.ps1` to'liq o'tadi va CI shu commitda yoki undan keyingisida
yashil. Oxirgi yashil CI redizayndan oldingi `e244f23` commitida edi. Phase 9 ni kutmasdan boshlash mumkin.

Ishni boshlashdan oldin G bo'limdagi eslatmalar o'qiladi.

## B. Qarorlar

### B.1 Foydalanuvchi qarorlari

| Qaror | Qayerda |
| --- | --- |
| Dasturlarni masofadan faqat admin boshqaradi | Phase 10 |
| Dasturlar ko'p va har xil, shuning uchun nomi bo'yicha qidiruv asosiy | 10.6 |
| Cheklovlarni o'qituvchi dars paytida ham ocha olmaydi | Phase 11 |
| O'qituvchi o'z xonasiga fon rasmi qo'yadi; bir nechta o'qituvchi bo'lsa, oxirgi qo'yilgani qoladi | 11.6 |
| O'quvchi kompyuterida Windows admin paroli terilmaydi; admin o'z ilovasidan vaqtinchalik kod oladi | Phase 12 |
| Tiklash kaliti yaratilmaguncha masofadan o'rnatish yoqilmaydi | 10.3, 10.5, 10.7 |
| Tashkilot kalitini almashtirish haqiqiy xonada sinaladi | 13.3 |

### B.2 Texnik qarorlar

| Savol | Qaror | Sabab |
| --- | --- | --- |
| Dastur qayerdan keladi | O'qituvchi kompyuteri winget bilan bir marta yuklaydi yoki admin o'z faylini tanlaydi, keyin LAN orqali tarqatadi | O'quvchi kompyuterida winget va internet kerak emas; winget CLI SYSTEM hisobida qo'llab-quvvatlanmaydi |
| Topshiriqni kim imzolaydi | Faqat tashkilot kaliti (`org_pk`). Yordamchi admin ro'yxatni ko'radi, lekin o'rnata olmaydi | Topshiriq SYSTEM huquqida istalgan kodni ishga tushiradi. Bekor qilish ro'yxati ham shunday himoyalangan (SECURITY 6) |
| O'chirish buyrug'i qayerdan olinadi | Agent uni bajarish paytida o'z reyestridan o'qiydi. Ilova faqat dastur kalitini va kerak bo'lsa parametr yuboradi | Tarmoqdan ixtiyoriy buyruq satri kelmaydi |
| Qachon bajariladi | Dars va imtihon yo'q paytda. Dars bo'lsa navbatda turadi, xuddi `update.put` kabi | Ishlab turgan dastur dars o'rtasida yopilmasin |
| Bir vaqtda nechta | Bitta kompyuterda bitta topshiriq, tarmoqda 4 ta yuborish | Windows Installer parallel ishlamaydi (1618); `update.rs`dagi chegara |
| Natija qanday aniqlanadi | Chiqish kodi va undan keyingi dasturlar ro'yxati birga | Ayrim `.exe`lar xatoda ham 0 qaytaradi |
| Qayta yuklash | Linor o'zi qilmaydi, "qayta yuklash kerak" deb ko'rsatadi | Saqlanmagan ish yo'qolmasin |
| Cheklovlar kimga | Faol sessiyadagi oddiy foydalanuvchi reyestriga (`HKEY_USERS\<SID>`). Administrator hisobiga tegilmaydi | Admin o'z hisobida erkin ishlaydi |
| Cheklovlar standart holati | Hammasi o'chiq | Yangilanishdan keyin mavjud xonalar o'zgarmasin |
| Kodning kuchi | Bitta kompyuter, bitta fayl (SHA-256), bir marta, 10 daqiqa, 5 xato urinish | Tarqalgan kod boshqa joyda ishlamaydi |
| O'quvchi tanlagan dastur qanday o'rnatiladi | Oynasiz, SYSTEM nomidan | Yuqori huquqli oyna orqali o'quvchi butun kompyuterga kira oladi |

### B.3 Birinchi versiyaga kirmaydi

- Office, Visual Studio kabi bir nechta faylli yoki o'z yuklovchisi bor dasturlar.
- Microsoft Store (`msix`, `appx`), ko'chma (`portable`) va `zip` paketlar.
- Faqat bitta foydalanuvchi uchun o'rnatilgan dasturni (Zoom, Roblox) o'chirish. U ro'yxatda "faqat shu foydalanuvchi uchun" deb
  ko'rinadi. SYSTEM o'quvchi papkasidagi faylni ishga tushirmaydi (PLAN A.5, 7-band).
- Drayverlar va Windows yangilanishlari.
- Muzlatilgan kompyuterga o'rnatish: avval eritiladi.
- O'qituvchilarni identifikatsiya qilish (g'oya foydalanuvchi qarori bilan rejadan chiqarilgan).

## C. Mavjud koddan nima ishlatiladi

| Kerak | Tayyor joyi |
| --- | --- |
| Baytlarni qabul qilish, xesh, vaqtinchalik fayl | `agent/src/update.rs`: `receive`, `TempFile`; `lists.rs::put` namunasi |
| Dars tugashini kutish | `agent/src/update.rs`: `switch_loop`, `switch` |
| Parallel yuborish, foiz, to'xtatish, sinov kompyuteri | `teacher/src-tauri/src/update.rs`: `Job`, `claim`, `deliver`, `upload` |
| Faylni UI'dan agentga olish (foydalanuvchi tokeni bilan) | `agent/src/files.rs`: `Pipe`, `Ask`; pipe xabarlari `file.data`, `file.chunk`, `file.next` |
| Jarayonni oynasiz yuritish, PowerShell'dan JSON | `linor-win/src/proc.rs`: `run_hidden`, `run_powershell`, `run_json` |
| Reyestr | `linor-win/src/registry.rs` (`HKEY_USERS` hozir faqat o'qiladi) |
| Sozlamani ushlab turish | `agent/src/win/ensure.rs`: `ensure_state` |
| Avvalgi holatni eslab, qaytarish | `linor-core/src/updaters.rs`: `record`, `restore`; `setup/src/win.rs`: `restore_profile` |
| Muammo belgisi | `App::set_problem`, `consts.rs::PROBLEMS`, `problem.<kod>` matnlari |
| Kod yaratish va o'qish | `linor-core/src/pair.rs`: `new_code`, `show_code`, `parse_code` |
| AppLocker, jumladan `.msi` taqiqi | `linor-core/src/applocker.rs` (`Msi` to'plami allaqachon faqat administratorga ruxsat beradi) |
| Jadval, sarlavha, tasdiq oynasi | `table.ts`, `PageHead`, `ConfirmModal`, `Check` |

Yangi joylar: `linor-core/src/soft.rs`, `linor-core/src/restrict.rs`, `linor-win/src/{soft,job,restrict}.rs`,
`agent/src/{soft,installs,wallpaper}.rs`, `teacher/src-tauri/src/{soft,winget,installs,wallpaper}.rs`.

## D. Protokol va ma'lumot

### D.1 Buyruqlar

| Buyruq | ALPN, rol | Turi | Mazmuni |
| --- | --- | --- | --- |
| `soft.list` | admin | oddiy | O'rnatilgan dasturlar |
| `soft.put` | admin | yuklash | args `sha256`, `size`, `ext`. Fayl bor bo'lsa, bayt kutmasdan javob beradi |
| `soft.run` | admin | oddiy | args `doc`: `soft_job` hujjati, tashkilot kaliti imzosi bilan |
| `soft.jobs` | admin | oddiy | Oxirgi 50 ta topshiriq va holati |
| `soft.cancel` | admin | oddiy | args `job_id`; faqat navbatdagisi bekor bo'ladi |
| `installs.get` | admin | oddiy | O'quvchining kutayotgan so'rovi yoki `null` |
| `installs.answer` | admin | oddiy | args `doc`: `install_grant` hujjati, tashkilot kaliti imzosi bilan |
| `wallpaper.set` | session, dars egasi, faqat LAN | yuklash | args `sha256`, `size`, `set_ms`, `style`, `by` |
| `wallpaper.get` | session, faqat LAN | oqim | Joriy rasm baytlari |

`linor/admin/1` faqat LAN endpoint'ida ishlaydi, shuning uchun bu ishlar internet orqali bajarilmaydi. `caps`ga `soft` va
`restrict` qo'shiladi. Eski agent bu buyruqlarni rad etadi, ilova "avval Linor'ni yangilang" deydi.

### D.2 Turlar

```text
InstalledProgram { key, name, version, publisher, scope, removal, protected }
  key      "m64\<kalit>" | "m32\<kalit>" | "user\<kalit>"
  scope    machine | user
  removal  msi | quiet | nsis | inno | burn | manual

SoftJob (imzolanadi) { job_id, issued_ms, targets: [agent_pk], request_id?, steps: [Step] }
Step     Install { sha256, ext, kind, args, name, version, ok_codes }
       | Remove  { key, name, args? }

JobState  queued | running | done | reboot | failed { code, exit } | cancelled

InstallGrant (imzolanadi) { request_id, agent_pk, sha256, issued_ms, args, answer }
  answer   allow | refuse | code { sha256(kod) }
```

- `StatusData`ga ixtiyoriy maydonlar: `soft_busy: bool`, `install_waiting: bool`, `wallpaper: { sha256, set_ms }`.
- `soft_job` va `install_grant` `SignedDoc` turi sifatida `doc.rs`ga qo'shiladi. Agent tekshiradi: imzochi aynan `org_pk`;
  `targets` yoki `agent_pk` o'ziniki; `issued_ms` hozirgi vaqtdan ko'pi bilan `PERMIT_SKEW_MS` farq qiladi; `job_id` oldin kelmagan.

### D.3 Siyosat (`PolicySettings.windows`)

| Maydon | Standart | Ma'nosi |
| --- | --- | --- |
| `wallpaper_locked` | `false` | O'quvchi fon rasmi va mavzuni o'zgartirmaydi |
| `settings_limited` | `false` | Sozlamalarda faqat ruxsat etilgan sahifalar ko'rinadi |
| `password_locked` | `false` | Ctrl+Alt+Del'da "Parolni o'zgartirish" yo'q |
| `store_off` | `false` | Microsoft Store ochilmaydi |
| `installs_locked` | `false` | Windows admin parolini so'ramaydi, so'rov darhol rad etiladi; Linor orqali so'rov yo'li ochiladi |

`POLICY_FORMAT` 2 bo'ladi, lekin hujjatdagi `format` faqat shu maydonlardan biri yoqilganda 2, aks holda 1 yoziladi. Aks holda
hali yangilanmagan kompyuterlar hamma siyosatni rad etadi.

### D.4 Konstantalar va fayllar

| Nom | Qiymat |
| --- | --- |
| `SOFT_MAX_BYTES` | 2 GiB; diskda uch baravar bo'sh joy kerak |
| `SOFT_STEP_MS`, `SOFT_REMOVE_WAIT_MS` | 30 daqiqa, 5 daqiqa |
| `SOFT_LIST_MAX`, `SOFT_KEEP_MS` | 2000 ta dastur, 24 soat |
| `INSTALL_CODE_MS`, `INSTALL_TRIES`, `INSTALL_REQUEST_MS` | 10 daqiqa, 5, 30 daqiqa |
| `WALLPAPER_MAX_BYTES`, `WALLPAPER_MAX_SIDE` | 5 MiB, 3840 piksel |
| O'quvchi: `DATA_DIR\soft\` | O'rnatuvchilar. Faqat SYSTEM va Administrators |
| O'quvchi: `DATA_DIR\public\` | Fon rasmi. O'quvchi faqat o'qiydi |
| O'quvchi: `state\soft_jobs.json`, `state\windows_before.json` | Topshiriqlar; cheklovdan oldingi qiymatlar |
| O'qituvchi: `TEACHER_DIR\soft\` | Yuklangan o'rnatuvchilar |

`DATA_DIR` UWF istisnosida, shuning uchun yangi papkalar muzlatilgan kompyuterda ham saqlanadi.

---

## Phase 9 — Tayyorgarlik va Windows sinovi

**Maqsad:** kod yozishdan oldin taxminlarni haqiqiy Windows 11 Education kompyuterida tekshirish. Hamma sinov muzlatilmagan,
o'quvchi hisobi oddiy foydalanuvchi bo'lgan kompyuterda bajariladi.

### Stage 9.1 — Sinov skripti

1. `scripts/windows-restrict-spike.ps1` yoziladi: `-Apply` cheklovlarni bittalab qo'yadi, `-Undo` avvalgi qiymatlarni qaytaradi,
   `-Report` natijani JSON qiladi. Skript birinchi qadamda eski qiymatlarni faylga yozadi.
2. `scripts/windows-soft-spike.ps1` yoziladi: SYSTEM nomidan (bir martalik rejalashtirilgan vazifa orqali) berilgan o'rnatuvchini jim o'rnatadi va
   o'chiradi, vaqt va chiqish kodini yozadi.
3. Ikkala skript kompyuterda nimani o'zgartirishi va qaytarishi boshida izohda yoziladi. Ish kompyuterida emas, sinov kompyuterida yurgiziladi.

### Stage 9.2 — Jim o'rnatish va o'chirish

1. Har turdan bittadan dastur sinaladi: MSI (7-Zip), NSIS, Inno Setup, Burn. O'rnatish, ustiga yangi versiya, o'chirish.
2. NSIS o'chiruvchisi o'zining nusxasini ochib, darhol tugashi tekshiriladi. Natija 10.3 dagi kutish usulini tasdiqlaydi.
3. Oynasi ochilib qoladigan `.exe` uchun: vaqt tugagach butun jarayonlar daraxti yopiladimi.
4. Dastur ochiq turganda uni yangilash va o'chirish nima beradi.

**Natija kalitlari:** `silent_msi_ok`, `silent_nsis_ok`, `silent_inno_ok`, `silent_burn_ok`, `job_kill_ok`.

### Stage 9.3 — Cheklovlar

Har qiymat uchun: darhol ishlaydimi yoki qayta kirish kerakmi, administrator hisobiga ta'sir qiladimi, o'chirilgach qaytadimi.

1. Fon rasmi: `Policies\ActiveDesktop\NoChangingWallPaper` va `Policies\System`dagi fon rasmi qiymatlari. Microsoft sahifasida
   rasm yo'li va joylashuv qiymatlarining nomi yozilmagan; `Wallpaper` va `WallpaperStyle` taxmini shu yerda tekshiriladi.
   Taqiq yoqiq paytda UI `SystemParametersInfoW` bilan rasmni almashtira oladimi.
2. Sozlamalar: `Policies\Explorer\SettingsPageVisibility` `showonly:` bilan. `NoControlPanel` **ishlatilmaydi**: u Sozlamalar ilovasini ham
   butunlay yopadi. Eski boshqaruv paneli uchun `RestrictCpl` va `control.exe`ni taqiqlash solishtiriladi.
3. Parol: `Policies\System\DisableChangePassword`.
4. Store: `SOFTWARE\Policies\Microsoft\WindowsStore\RemoveWindowsStore`, foydalanuvchi darajasida.
5. Parol oynasi: `HKLM\...\Policies\System\ConsentPromptBehaviorUser` = 0. O'quvchi hisobida `.msi` va "Administrator nomidan" ochilganda nima
   ko'rinadi; administrator hisobida oddiy tasdiq oynasi qoladimi; `LinorAgent` xizmati va yangilanishi ishlaydimi.

**Natija kalitlari:** har qiymat uchun `<nom>_ok`, `<nom>_relogin`.

### Stage 9.4 — AppLocker

1. `docs/PLAN.md` 5.6 ning "Tekshiruv" ro'yxati shu kompyuterda bajariladi. CI'da birinchi `enforce` 90 soniyada ishlamagan: sababi topildi va tuzatildi (B-1).
2. `audit` rejimida bir kun oddiy ish: qaysi kerakli dasturlar to'silishi ro'yxati.
3. `enforce` paytida SYSTEM nomidan `.msi` va `.exe` o'rnatiladi: Phase 10 shunga tayanadi.
4. O'tsa, `APPLOCKER_OK` = `true` alohida commit bilan yoqiladi. O'tmasa, 11.4 cheklovi "qisman" bo'lib qoladi (E bo'lim, 2-xavf).

### Stage 9.5 — Xulosa

1. Natijalar `docs/spikes/next.md`ga yoziladi. Farq chiqsa, shu rejaning tegishli Point'i tuzatiladi va `docs/DECISIONS.md`ga yoziladi.

**Chiqish sharti:** `silent_msi_ok`, `job_kill_ok` va `ConsentPromptBehaviorUser` natijasi ma'lum. Qolgan "yo'q" javoblar faqat o'sha
cheklovni rejadan chiqaradi.

---

## Phase 10 — Dasturlarni masofadan boshqarish

### Stage 10.1 — Turlar va qoidalar

1. `linor-core/src/soft.rs`: D.2 dagi turlar, `ts-rs` bilan. `doc.rs`ga `soft_job`.
2. `fn removal(entry) -> Removal`: `WindowsInstaller` = 1 va GUID bo'lsa `msi`; `QuietUninstallString` bo'lsa `quiet`; `_is1` bilan tugasa `inno`;
   fayl belgisi bo'yicha `nsis` yoki `burn`; aks holda `manual`.
3. `fn command(uninstall_string, removal, args) -> (exe, args)`: qo'shtirnoqli va qo'shtirnoqsiz yo'llar; `msiexec /I{GUID}` `/X{GUID} /quiet /norestart`ga aylanadi.
   Fayl `Program Files`, `ProgramData` yoki `Windows` ichida bo'lishi va oddiy foydalanuvchi uni yoza olmasligi shart, aks holda `manual`.
4. `fn protected(entry)`: Linor, Microsoft Edge va WebView2, `SystemComponent` = 1 bo'lganlar, drayver paketlari. Bularni o'chirish rad etiladi.
5. `fn detect(bytes) -> InstallerKind`: MSI (OLE sarlavhasi), NSIS, Inno Setup, Burn, noma'lum. Har tur uchun standart jim parametrlar jadvali.
6. `fn outcome(kind, exit, ok_codes, before, after) -> JobState`: MSI uchun 0, 1641 va 3010 muvaffaqiyat (oxirgi ikkitasi `reboot`), 1605 o'chirishda
   `done`, 1618 qayta urinish. Ro'yxatda o'zgarish bo'lmasa `failed`.
7. `consts.rs`ga D.4 qiymatlari.
8. Testlar: haqiqiy reyestr qatorlaridan namunalar (qo'shtirnoqsiz yo'l, bo'sh joyli yo'l, `rundll32`, foydalanuvchi papkasidagi fayl); har tur uchun `outcome`;
   himoyalangan dasturlar; begona imzo, begona `targets`, eski `issued_ms`.

### Stage 10.2 — O'rnatilgan dasturlar ro'yxati

1. `linor-win/src/registry.rs`: ichki kalitlar ro'yxati, 64 va 32 bitli ko'rinish.
2. `linor-win/src/soft.rs`: `installed() -> Vec<InstalledProgram>`; ikki `HKLM` ko'rinishi va kirgan foydalanuvchining `Uninstall` kaliti. Nomsiz,
   `ParentKeyName` bor va `SystemComponent` qatorlar tashlanadi.
3. `Platform`ga `installed_programs()`; soxta platforma testlar uchun.
4. `soft.list` buyrug'i `ops.rs`, `commands.rs`da; `SOFT_LIST_MAX`dan ortig'i kesiladi va `truncated` qaytadi.
5. Testlar: `ops.rs` jadvali (o'qituvchi roli `forbidden`, internet `LanOnly`); haqiqiy Windows'da ro'yxat bo'sh emas va o'qish 2 soniyadan oshmaydi.

**Tekshiruv.** Ro'yxat "O'rnatilgan ilovalar" oynasi bilan solishtiriladi: Linor tashlagan qatorlar tushuntiriladi.

### Stage 10.3 — Bajaruvchi

1. `linor-win/src/job.rs`: jarayon Job Object ichida, oynasiz boshlanadi; `wait(timeout)` butun daraxt tugashini kutadi (NSIS nusxasi ham shu yerda
   kutiladi); vaqt tugasa daraxt yopiladi.
2. `agent/src/soft.rs`: `Platform::run_installer`; navbat `state\soft_jobs.json`da, atomik yoziladi.
3. `soft.run`: hujjat D.2 bo'yicha tekshiriladi; faylning bori va xeshi; `freeze` holati `frozen` bo'lsa `conflict` (`frozen`). Takror `job_id` xato emas, joriy holatni qaytaradi.
   Xona hujjatida `recovery_pk` bo'lmasa `conflict` (`no_recovery`): bu kompyuter tiklash kalitini hali bilmaydi, kalit o'g'irlansa uni qaytarib bo'lmaydi.
4. `soft_loop`: dars, imtihon, xizmat oynasi va Linor yangilanishi yo'q paytda keyingi qadam. Ishga tushirishdan oldin fayl xeshi qayta tekshiriladi.
   MSI: `msiexec /i <fayl> /quiet /norestart /l*v <log>`.
5. O'zaro kutish: topshiriq ishlayotganda `update::switch` va `begin_maintenance` kutadi. Dars boshlansa, ishlayotgan qadam tugatiladi, keyingisi kutadi.
6. Har qadamdan oldin topshiriq imzosi joriy `org_pk` bilan qayta tekshiriladi: kalit almashtirilgach, eski kalit imzolagan navbat bekor bo'ladi.
7. O'chirishdan keyin dastur ro'yxatdan yo'qolishi `SOFT_REMOVE_WAIT_MS`gacha kutiladi.
8. Agent qayta ishga tushsa: `running` qadam qayta bajarilmaydi, ro'yxatga qarab `done` yoki `failed` (`interrupted`) bo'ladi.
9. Jurnal: `soft` hodisasi `{"action","name","version","result","exit","by"}`. O'rnatuvchi logi xatoda `logs\`da qoladi va `diag.get`ga oxirgi 50 qatori qo'shiladi.
10. Testlar (soxta platforma): `recovery_pk`siz xona; kalit almashgandan keyingi navbat; dars paytida kutish; 1618 dan keyin qayta urinish; vaqt tugashi; agent uzilishi; takror va begona hujjat; yordamchi admin
   imzosi rad etilishi; muzlatilgan kompyuter; himoyalangan dastur.

### Stage 10.4 — Faylni yetkazish

1. `soft.put`: `update.rs::receive` umumiy qilib chiqariladi; fayl `soft\<sha256>.<ext>`; `ext` faqat `msi` yoki `exe`.
2. Joy tekshiruvi: hajmning uch baravari va `DISK_MIN_FREE`. Bir vaqtda bitta yuklash.
3. Tozalash: topshirig'i tugagan fayl darhol, egasiz fayl `SOFT_KEEP_MS`dan keyin o'chiriladi.
4. O'qituvchi tomonida `update.rs`dagi bo'laklab yuborish va foiz umumiy funksiyaga chiqariladi; yangilash testlari o'zgarmasdan o'tadi.
5. Testlar: uzilgan yuklash qoldiq qoldirmaydi; noto'g'ri xesh; joy yetmasligi; fayl bor bo'lsa bayt yuborilmaydi.

### Stage 10.5 — O'qituvchi ilovasi: ombor va topshiriqlar

1. `db.rs`ga yangi migratsiya: `soft_items` (nom, versiya, nashriyotchi, `winget_id`, fayl, xesh, hajm, tur, parametr), `soft_links` (o'rnatilgan dastur nomi va
   nashriyotchisi → `winget_id`), `soft_jobs` (topshiriq, kompyuter, holat, kod, vaqt).
2. O'z faylini qo'shish: fayl `TEACHER_DIR\soft\`ga nusxalanadi, xesh va tur aniqlanadi, imzosi `Get-AuthenticodeSignature` bilan o'qiladi. Imzosiz
   faylda ogohlantirish. Noma'lum `.exe`da admin jim parametrni o'zi yozadi.
3. `soft_run(action, item, targets)`: hujjat tashkilot kaliti bilan imzolanadi. Yetkazish: `soft.put`, keyin `soft.run`. Boshqaruv qulflansa, yangi yetkazish boshlanmaydi.
   Tiklash kaliti yo'q bo'lsa (`rotation::recovery_pk` = `None`) `no_recovery` xatosi, hech narsa yuborilmaydi.
4. Sinov kompyuteri: bittadan ortiq kompyuterga yuborish o'sha dastur va versiya kamida bitta kompyuterda muvaffaqiyatli bo'lgach ochiladi.
5. O'chiq kompyuterlar: topshiriq ilovada saqlanadi, kompyuter LAN'da ko'ringach o'sha paytda imzolanib yuboriladi (eski imzo `issued_ms` tekshiruvidan
   o'tmaydi). Imzo uchun Boshqaruv ochiq bo'lishi kerak: yopiq bo'lsa, "Boshqaruv ochilganda yuboriladi" deb ko'rsatiladi. 7 kundan keyin eskiradi.
6. Holat: `soft.jobs` ochiq sahifada 2 soniyada, fonda 30 soniyada so'raladi. Natija `audit`ga yoziladi.
7. Tauri buyruqlari: `soft_state`, `soft_add_file`, `soft_run`, `soft_cancel`, `soft_forget`.
8. Testlar: parallel chegara; to'xtatish; o'chiq kompyuter qaytishi; sinovsiz "Hammasiga" rad etilishi; tiklash kalitisiz rad etilishi; yordamchi adminda `forbidden`; migratsiya eski bazadan.

### Stage 10.6 — Nomi bo'yicha qidirish (winget)

1. `winget.rs`: winget borligi va versiyasi. Yo'q bo'lsa qidiruv o'rnida tushuntirish va "O'z faylimni tanlayman".
2. Qidiruv: `winget search --query <matn> --source winget --count 20 --accept-source-agreements --disable-interactivity`. Natija jadval bo'lib keladi (JSON yo'q): ustunlar
   sarlavha qatoridagi joylariga qarab ajratiladi, sarlavha matniga tayanilmaydi. "Topilmadi" kodi `-1978335212`.
3. Birinchi qidiruv sekin bo'lishi mumkin (sinovda 23 soniya): sahifa ochilganda ombor fonda yangilanadi, qidiruvda kutish belgisi va bekor qilish bor.
4. Yuklash: `winget download --id <id> -e --scope machine --architecture x64 -d <papka>`. Buyruq o'rnatuvchi va yonida manifest (`.yaml`) beradi, xeshni o'zi tekshiradi.
   `machine` topilmasa, "faqat bitta foydalanuvchi uchun" degan sabab bilan rad etiladi.
5. Manifestdan: `PackageVersion`, `InstallerType`, `InstallerSha256`, `InstallerSwitches`, `InstallerSuccessCodes`, `ProductCode`, `Dependencies`. YAML o'quvchi kutubxona
   tanlanadi, `cargo audit` va litsenziyasi tekshiriladi, sabab `docs/DECISIONS.md`ga yoziladi. Fayl xeshi manifest bilan yana solishtiriladi.
6. Bog'liq paketlar (masalan VC++ Redistributable) shu topshiriqning oldingi qadamlari bo'ladi. `msix`, `portable`, `zip` turlari tushunarli matn bilan rad etiladi.
7. Yangilanishlar: `soft_links`dagi dasturlar uchun oxirgi versiya kuniga bir marta va tugma bilan so'raladi. Linor o'rnatgan dastur o'zi bog'lanadi; boshqasida admin
   "Bu o'sha dasturmi?" savolini bir marta tasdiqlaydi. Versiya solishtirib bo'lmasa, "noma'lum" deyiladi, eski deb emas.
8. Testlar: saqlangan winget chiqishlari (inglizcha va ruscha sarlavha, keng belgilar, bo'sh natija); manifest namunalari; versiya solishtirish. Haqiqiy winget testlarda chaqirilmaydi.

### Stage 10.7 — Sahifa

1. Kanvasda taxta: "Boshqaruv" → "Dasturlarni o'rnatish". Holatlar: bo'sh, ro'yxat, qidiruv, tasdiq, jarayon, xato, winget yo'q. Foydalanuvchi tasdig'i.
2. `AdminPage.tsx`ga `soft` bo'limi. Yordamchi adminda ro'yxat ko'rinadi, amallar o'chiq va sababi yozilgan.
3. Ro'yxat: dastur, nashriyotchi, "18/20", "5 tasi eski", versiyalar. Filtr: hammasi, eskirgan, hammada yo'q. Dastur ochilsa, kompyuterlar kesimi.
4. Kompyuter tanlash: xona, bir nechta kompyuter yoki "bu dastur yo'qlariga".
5. O'chirishda tasdiq oynasi: dastur nomi, kompyuterlar soni, dasturning o'z ma'lumotlari ham yo'qolishi mumkinligi. `manual` turida tugma o'rnida
   "Qo'lda o'chiriladi" va parametr kiritish.
6. Natija har kompyuter uchun: navbatda, yuborilmoqda, o'rnatilmoqda, tayyor, qayta yuklash kerak, o'chiq, xato va sababi. "Xatolarini takrorlash".
7. Tiklash kaliti yo'q bo'lsa: ro'yxat ko'rinadi, amallar o'chiq, tepada sababi va "Tiklash kalitini yaratish" tugmasi (Zaxira varag'iga olib boradi).
   Kalit faqat bir marta yaratiladi, o'rnatishda fayli ham, paroli ham so'ralmaydi.
8. Matnlar: "Dasturlar" so'zi dars oynasida boshqa ma'noda ishlatiladi, shuning uchun bu yerda doim "Dasturlarni o'rnatish".
9. Testlar: `SoftTab.test.tsx`: har holat, tiklash kaliti yo'q, sinovsiz "Hammasiga" o'chiq, o'chirish tasdig'i, yordamchi admin, klaviatura bilan boshqarish.

### Stage 10.8 — Tekshiruv

1. `scripts/windows-smoke.ps1`ga: kichik MSI SYSTEM nomidan o'rnatiladi, ro'yxatda ko'rinadi, o'chiriladi.
2. Odam bajaradi, kamida 3 kompyuterda:
   - [ ] 7-Zip nomi bilan topiladi, bitta kompyuterda sinaladi, keyin hammasiga o'rnatiladi;
   - [ ] eski versiya yangilanadi, ro'yxatda yangi raqam ko'rinadi;
   - [ ] NSIS, Inno va MSI dastur bittadan o'chiriladi;
   - [ ] dars paytida yuborilgan topshiriq dars tugagach bajariladi;
   - [ ] o'chirilgan kompyuter yoqilgach dasturni oladi;
   - [ ] jim ishlamaydigan `.exe` vaqt tugagach "xato" bo'ladi va kompyuterda ochiq jarayon qolmaydi.

---

## Phase 11 — O'quvchi cheklovlari

### Stage 11.1 — Siyosat maydonlari

1. `policy/base.rs`: `WindowsPolicy` (D.3), `PolicySettings.windows`. `POLICY_FORMAT` = 2.
2. O'qituvchi `policy.rs`: hujjatning `format`i zarur eng kichik qiymat (`fn needed_format(&settings)`).
3. Testlar: eski hujjat o'zgarmasdan o'qiladi va imzosi buzilmaydi; cheklovsiz siyosat 1, cheklovli siyosat 2 formatda; 1-formatni biladigan agent ikkinchisini rad etib, eskisini
   saqlaydi va ilova "Linor'ni yangilang" deydi.

### Stage 11.2 — Foydalanuvchi reyestri

1. `linor-win/src/registry.rs`: `set_user_dword`, `set_user_string`, `delete_user_value`. Mavjud `write` ildiz kalitni parametr sifatida oladi.
2. `linor-win/src/session.rs`: `active_user_sid()` va `is_admin_user()`: token guruhlarida `S-1-5-32-544` bormi, "faqat rad etish uchun" belgisi bilan ham.
3. `linor-core/src/restrict.rs`: `wanted(&WindowsPolicy, wallpaper) -> Vec<Value>` va barcha mumkin bo'lgan qiymatlar ro'yxati; sof funksiya.
4. `agent/src/win/ensure.rs`ga qadam: administrator bo'lmagan faol foydalanuvchi uchun qiymatlar qo'yiladi, sessiya almashganda darhol takrorlanadi. Birinchi o'zgarishdan oldingi
   qiymat `windows_before.json`ga yoziladi; cheklov o'chirilsa qaytariladi.
5. O'zgarishdan keyin `WM_SETTINGCHANGE`; 9.3 da qayta kirish kerak deb topilgan cheklovlar uchun status'da "keyingi kirishda ishlaydi".
6. `setup` `uninstall`: qiymatlar qaytariladi. O'quvchi tizimga kirmagan bo'lsa, profil reyestri `RegLoadKeyW` bilan vaqtincha yuklanadi; bo'lmasa `warn` va qayta urinish mumkin.
7. Testlar: yoqish, o'chirish, avvalgi maktab qiymatini saqlash, ikki foydalanuvchi, administratorga tegmaslik.

### Stage 11.3 — Sozlamalar, parol, Store

1. `settings_limited`: `showonly:` ro'yxati. Ochiq qoladi: ovoz, ekran, sichqoncha, klaviatura, til, maxsus imkoniyatlar. Tarmoq, hisoblar, vaqt, ilovalar, yangilanish, maxfiylik yopiq.
   Ro'yxat `consts.rs`da.
2. Eski boshqaruv paneli 9.3 da tanlangan usul bilan yopiladi.
3. `password_locked`, `store_off`.
4. "Tizim vositalari" (`taskmgr.exe`, `regedit.exe`, `cmd.exe`) uchun yangi kalit qo'shilmaydi: `apps.deny_exe`dagi tayyor to'plam ishlatiladi, sahifada unga havola turadi.
5. Testlar: `restrict.rs` namunalari; bitta kalit boshqasiga ta'sir qilmasligi.

### Stage 11.4 — Dastur o'rnatish taqiqi

1. `installs_locked`: `ConsentPromptBehaviorUser` = 0, avvalgi qiymat saqlanadi va qaytariladi. Bu qiymat faqat oddiy foydalanuvchilarga tegishli.
2. Shu kalit AppLocker `enforce` bilan birga to'liq ishlaydi: usiz o'quvchi faqat o'zi uchun o'rnatadigan va ko'chma dasturlarni ochaveradi. Sahifa holatni rostini aytadi: "To'liq" yoki "Qisman".
3. Tavsiya etilgan yo'l: AppLocker avval bir hafta `audit`, keyin `enforce`. Kerakli dastur to'silsa, `allow_paths`ga qo'shiladi.
4. Testlar: kalit o'chirilganda Windows'ning avvalgi qiymati; maktab guruh siyosati qo'ygan qiymat almashtirilmaydi va `problem` bilan aytiladi.

### Stage 11.5 — "O'quvchi administrator" ogohlantirishi

1. `PROBLEM_ADMIN` = `student_admin`: dars bo'lgan yoki o'quvchi kirgan sessiya foydalanuvchisi administrator bo'lsa qo'yiladi. Cheklovlar bunday hisobda qo'yilmaydi va sabab shu bo'ladi.
2. O'rnatuvchining yakuniy xulosasida ham shu ogohlantirish.
3. `problem.student_admin` matnlari va `docs/manual/troubleshooting.md` bo'limi: hisobni oddiy foydalanuvchiga aylantirish.
4. Testlar: soxta platforma; administrator chiqib, o'quvchi kirganda belgi yo'qoladi.

### Stage 11.6 — O'qituvchining fon rasmi

1. O'qituvchi ilovasi: `png` yoki `jpg` tanlanadi, `WALLPAPER_MAX_SIDE`gacha kichraytirilib, oynaning o'zida (`canvas`) qayta JPEG qilinadi, yangi kutubxona kerak emas. Asl fayl yuborilmaydi, shuning uchun undagi joylashuv kabi ma'lumot ham ketmaydi.
2. Agent `wallpaper.set`: hajm, xesh, JPEG sarlavhasi; `DATA_DIR\public\wallpaper-<xesh>.jpg`. Papka SDDL'i: SYSTEM va Administrators to'liq, Users o'qish. Yangi nom Windows keshini chetlab o'tadi. Eski rasm keyingi
   muvaffaqiyatdan keyin o'chiriladi.
3. "Oxirgisi qoladi": agent faqat saqlanganidan katta `set_ms`ni oladi va kelajakdagi vaqtni 5 daqiqadan ortiq qabul qilmaydi. Teng yoki eski bo'lsa `conflict`.
4. Qo'yish: agent siyosat qiymatini yozadi, o'quvchi UI `SystemParametersInfoW` bilan darhol almashtiradi (yangi pipe xabari `wallpaper`). SYSTEM foydalanuvchi profiliga yozmaydi.
5. O'chiq kompyuterlar: ilova `status.wallpaper` bo'yicha xonadagi eng yangi rasmni topadi, o'zida bo'lmasa `wallpaper.get` bilan oladi va qolganlarga beradi. Shunda rasmni qo'ygan o'qituvchi yo'q bo'lsa ham xona bir xil bo'ladi.
6. "Avvalgi rasmga qaytarish": ilova xona bo'yicha oxirgi 2 ta rasmni saqlaydi. "Rasmni olib tashlash" Windows'ning oldingi rasmini qaytaradi.
7. Chap panel (`Rail.tsx`): "Fon rasmi" vositasi; varaqda tanlash, namuna, joylashuvi (to'ldirish, sig'dirish), kim va qachon qo'ygani. U tanlangan kompyuterlarga emas, butun xonaga tegishli: panel buni aniq yozadi va kompyuter tanlanmaganda ham ishlaydi.
8. Fon rasmi `wallpaper_locked` o'chiq bo'lsa ham qo'yiladi, lekin o'quvchi uni almashtira oladi.
9. Testlar: eski rasm yangisini bosmaydi; soati oldinda ketgan kompyuter; katta yoki buzuq fayl; dars egasi bo'lmagan o'qituvchi `NotOwner`; internet yo'lida `LanOnly`; `Rail` varag'i.

### Stage 11.7 — "Windows cheklovlari" bo'limi

1. Kanvasda taxta va foydalanuvchi tasdig'i.
2. `WindowsCard.tsx` `PolicyTab.tsx`da, `BrowserCard` namunasida: beshta kalit, har birida bir qatorli izoh. "Tavsiya etilganini yoqish" hammasini yoqadi.
3. Kompyuterlar sonida: nechtasi qo'llagan, nechtasi qayta kirishni kutadi, nechtasida o'quvchi administrator.
4. Testlar: har kalit loyihaga yoziladi; "Qisman" holati; yangilanmagan kompyuterlar haqida ogohlantirish.

### Stage 11.8 — Tekshiruv

Odam bajaradi, o'quvchi hisobida:

- [ ] fon rasmini o'zgartirib bo'lmaydi, o'qituvchi qo'ygan rasm darhol va qayta yoqilgandan keyin ham turadi;
- [ ] Sozlamalarda faqat ruxsat etilgan sahifalar bor, `ms-settings:network` yopiq sahifani ochmaydi;
- [ ] Ctrl+Alt+Del'da parolni o'zgartirish yo'q, Store ochilmaydi;
- [ ] `.msi` va "Administrator nomidan" parol so'ramaydi va o'rnatmaydi;
- [ ] administrator hisobida hammasi odatdagidek;
- [ ] kalitlar o'chirilganda va Linor o'chirilganda avvalgi sozlamalar qaytadi.

---

## Phase 12 — Vaqtinchalik kod bilan o'rnatish

### Stage 12.1 — O'quvchining so'rovi

1. Pipe xabarlari: `install.ask` (UI → agent: nom, hajm), baytlar mavjud `file.chunk`/`file.next` bilan, `install.state` (agent → UI), `install.code` (UI → agent). UI faylni foydalanuvchi huquqi bilan o'qiydi.
2. Agent faylni `soft\`ga yozadi, xesh, tur va imzoni aniqlaydi. Tekshiruv faqat shu himoyalangan nusxada, asl fayl keyin almashtirilsa ham ta'siri yo'q.
3. Chegaralar: `installs_locked` yoqiq; bitta kompyuterda bitta so'rov; `INSTALL_REQUEST_MS`; `SOFT_MAX_BYTES` va bo'sh joy; imtihon va muzlatishda rad etiladi. So'rov tugasa fayl o'chadi. Rad etilgandan keyin yangi so'rov 1 daqiqadan so'ng.
4. `status.install_waiting` va `installs.get`: fayl nomi, hajmi, xeshi, turi, nashriyotchi yoki "imzosiz", o'quvchi ismi.
5. Testlar: buzuq oqim, katta fayl, ikkinchi so'rov, muddat tugashi, UI uzilishi.

### Stage 12.2 — Javob va kod

1. `install_grant` tashkilot kaliti bilan imzolanadi va `installs.answer` orqali keladi: ruxsat, rad yoki kod xeshi.
   Tiklash kaliti sharti (`no_recovery`, 10.3) bu yo'lda ham amal qiladi.
2. Agent kodning faqat xeshini xotirada saqlaydi. Muddat monoton soatda, `INSTALL_CODE_MS`. To'g'ri kod bir marta ishlaydi; `INSTALL_TRIES` xatodan keyin so'rov bekor bo'ladi. Agent qayta ishga tushsa, kod yo'qoladi.
3. Qabul qilingach fayl 10.3 dagi bajaruvchiga topshiriq bo'lib o'tadi. Farqi: dars bo'lsa ham boshlanadi, chunki admin aynan hozir ruxsat berdi; imtihonda emas.
4. Jurnal: `install_ask`, `install_allow`, `install_refuse`, `install_code_wrong`. Kodning o'zi logga yozilmaydi.
5. Testlar: boshqa kompyuter, fayl yoki so'rov uchun kod; eskirgan, ishlatilgan kod; 5 xato; begona va yordamchi admin imzosi; parallel ikki urinish.

### Stage 12.3 — Oynalar

1. Kanvasda taxtalar: o'quvchi oynasi (tanlash, kutish, kod, o'rnatilmoqda, natija) va admin so'rovi. Foydalanuvchi tasdig'i.
2. O'quvchi: tray menyusida "Dastur o'rnatish" (faqat `installs_locked`da), yangi oyna. Kod maydoni `XXXX-XXXX`, kichik harf va chiziqcha farqsiz. Xatoda qolgan urinishlar soni.
3. Admin: yopiq bo'lmagan Boshqaruvda belgi va "Dasturlarni o'rnatish" sahifasining tepasida so'rovlar. Uch amal: "Ruxsat berish", "Kod olish" (kod, sanoq, qaysi kompyuter), "Rad etish".
4. Imzosiz yoki noma'lum `.exe` alohida ko'rsatiladi. Jim parametri noma'lum bo'lsa, admin uni yozmaguncha ruxsat tugmasi o'chiq.
5. Boshqaruv yopiq bo'lsa, so'rov borligi ko'rinadi, amal uchun parol so'raladi.
6. Testlar: ikki tomonning har holati; muddat tugashi; parametrsiz ruxsat bloklanishi.

### Stage 12.4 — Tekshiruv

- [ ] o'quvchi `.msi` tanlaydi, admin kod oladi, kod bilan dastur oynasiz o'rnatiladi;
- [ ] shu kod boshqa kompyuterda va ikkinchi marta ishlamaydi, 10 daqiqadan keyin eskiradi;
- [ ] "Ruxsat berish" kodsiz ishlaydi, "Rad etish" sababini o'quvchi ko'radi;
- [ ] so'rovdan keyin asl fayl almashtirilsa, tekshirilgan nusxa o'rnatiladi;
- [ ] jarayonda o'quvchi ekranida yuqori huquqli oyna ochilmaydi.

---

## Phase 13 — Hujjatlar va yakun

### Stage 13.1 — Xavfsizlik

1. `docs/SECURITY.md`ga yangi bo'lim. Halol yoziladi: shu paytgacha o'quvchi kompyuteriga yangi kod faqat reliz kaliti bilan kelgan, endi tashkilot kaliti ham SYSTEM huquqida dastur o'rnata oladi. Demak, kalit fayli va
   paroli birga o'g'irlansa, zarar kattaroq.
2. Himoyalar sanaladi: imzo faqat `org_pk`, LAN, Boshqaruv paroli va o'z-o'zidan qulflanishi, jurnal, kalitni almashtirish.
3. Alohida kod ko'rigi: `soft.run`, `soft.put`, `installs.answer`, `command()`, `public\` huquqlari, reyestrni qaytarish.

### Stage 13.2 — Yo'riqnomalar va maxfiylik

1. `docs/manual/admin.md`: dasturlarni o'rnatish, cheklovlar, vaqtinchalik kod, jim ishlamaydigan dasturlar. 1-bo'limda o'quvchi hisobi oddiy bo'lishi takrorlanadi.
2. `docs/manual/teacher.md`: fon rasmi. `troubleshooting.md`: chiqish kodlari, winget yo'qligi, "qisman" holati.
3. `docs/privacy/notice.md` va `about.privacy`: o'rnatilgan dasturlar ro'yxati ham o'qiladi, faqat bitta foydalanuvchi uchun o'rnatilganlari bilan birga.
4. `docs/RELEASE.md`: avval o'qituvchi ilovalari, keyin o'quvchi kompyuterlari yangilanadi, cheklovlar esa shundan keyin yoqiladi (siyosat formati 2).

### Stage 13.3 — Yakuniy tekshiruv

1. To'liq `scripts/check.ps1`, CI va `windows-smoke.ps1`.
2. Oldingi versiyadan yangilash: baza migratsiyasi, eski siyosat, eski agent bilan yangi ilova.
3. Dars sinovi: kamida 5 kompyuter, bitta haqiqiy dars, 10.8, 11.8 va 12.4 ro'yxatlari. Natija `docs/TESTLOG.md`ga.
4. Kalitni almashtirish sinovi, `docs/manual/admin.md`ning "Tashkilot kalitini almashtirish" bo'limi bo'yicha, kamida 3 kompyuterda:
   - [ ] tiklash kaliti oldindan yaratilgan, kompyuterlar uni xonada olgan;
   - [ ] kalit almashtirilgach, yoniq kompyuterlar yangisini o'zi oladi, o'chig'i ro'yxatda qoladi va yoqilgach oladi;
   - [ ] eski kalit bilan (almashtirishdan oldingi zaxiradan tiklangan ilovada) yangi kalitni olgan kompyuterga dastur o'rnatib bo'lmaydi;
   - [ ] yangi kalit bilan o'rnatiladi, o'qituvchilar yangi ruxsatnoma bilan ulanadi.
5. Yangi versiya raqami `docs/RELEASE.md` tartibida.

---

## E. Xavflar

| # | Xavf | Nima qilinadi |
| --- | --- | --- |
| 1 | Admin kaliti o'g'irlansa, butun maktabda kod ishga tushadi | Imzo faqat tashkilot kalitida, LAN, jurnal; tiklash kaliti majburiy, kalit almashtiriladi; 13.1 da alohida ko'rik |
| 2 | AppLocker Windows 11'da ishonchli chiqmaydi | 9.4 da aniqlanadi. Unda parol oynasi va Store yopiladi, ko'chma dasturlar ochiq qoladi va sahifa "Qisman" deydi |
| 3 | O'rnatuvchi oynada javob kutib qoladi | Vaqt chegarasi, daraxt yopiladi, sinov kompyuteri |
| 4 | Xato dastur butun xonani buzadi | Avval bitta kompyuter; bir xonadan boshlash; himoyalangan ro'yxat |
| 5 | winget chiqish formati o'zgaradi | Ajratish bitta modulda, namuna testlar; ishlamasa o'z fayli yo'li qoladi |
| 6 | Siyosat qiymatlari darhol ishlamaydi | 9.3 da o'lchanadi, status "keyingi kirishda" deb aytadi |
| 7 | Maktabning o'z guruh siyosati bilan ziddiyat | Qiymat almashtirilmaydi, `problem` ko'rsatiladi |
| 8 | Parallel ish bilan konflikt | A bo'limdagi boshlash sharti, G.1 |

## F. Ochiq savollar

Javob bo'lmasa, ustundagi standart qaror qoladi.

| Savol | Standart |
| --- | --- |
| Yordamchi admin ham dastur o'rnatsinmi? | Yo'q, faqat tashkilot kaliti egasi |
| Sozlamalarda qaysi sahifalar ochiq qolsin? | 11.3 dagi ro'yxat |
| O'quvchi o'rnatish so'rovini dars paytida ham yubora olsinmi? | Ha, imtihondan tashqari |

## G. Bajarishdagi eslatmalar

Bular reja tuzilayotganda kod va hujjatlarni o'qib, winget'ni sinab topilgan. Tegishli Stage'dan oldin o'qiladi.

### G.1 Ish tartibi

1. Shu shoxchada boshqa sessiya ham ishlashi mumkin. Har safar avval `git status`; commitga faqat o'z fayllari nomi bilan qo'shiladi
   (`git commit --only <fayllar>`), `git add -A` ishlatilmaydi. Begona o'zgarish qaytarilmaydi.
2. `proto.rs`, `consts.rs`, `db.rs`, `commands.rs` va `locales/` ikki sessiyada bir vaqtda o'zgartirilmaydi. Migratsiya raqami ish boshlanganda `MIGRATIONS`dan
   olinadi, bu hujjatdan emas.
3. Sinov skriptlari, cheklovlar va o'rnatuvchilar ishlab chiquvchining kompyuterida yurgizilmaydi, faqat alohida sinov kompyuterida.
4. Soxta platforma bilan o'tgan test "haqiqiy kompyuterda ishlaydi" degani emas. Hisobotda ikkalasi alohida aytiladi.

### G.2 Parol va kalitlar

1. Admin dastur o'rnatishda faqat Boshqaruv parolini kiritadi. Tashkilot kaliti ilova ichida o'zi imzolaydi. Tiklash kaliti fayli o'rnatishda so'ralmaydi.
2. Boshqaruv paroli va Windows admin paroli boshqa-boshqa narsa: oyna matnlarida "admin paroli" emas, doim "Boshqaruv paroli" yoziladi.
3. Boshqaruv 5 daqiqa harakatsizlikda yopiladi (`admin.rs`, `IDLE`). Katta dasturni ko'p kompyuterga yuborish bundan uzoq davom etadi: topshiriq hamma yoniq kompyuter uchun
   boshida bir marta imzolanadi, qulf yetkazishni yarmida uzsa, qolganlari "Boshqaruv ochilganda yuboriladi" bo'lib turadi. Yetkazish uchun `IDLE` uzaytirilmaydi.
4. Kalitni almashtirish o'g'irlikdan keyingi chora, oldini olmaydi. Muntazam almashtirish taklif qilinmaydi: har safar hamma o'qituvchiga yangi ruxsatnoma kerak.
5. Parol almashtirilsa ham eski zaxira eski parol bilan ochiladi: yo'riqnomada yangi zaxira saqlash va eskisini o'chirish aytiladi.

### G.3 O'rnatish va o'chirish

1. NSIS o'chiruvchisi o'z nusxasini ochib, darhol tugaydi. Birinchi jarayon tugashini kutish yetmaydi: Job Object va ro'yxatdan yo'qolish kutiladi.
2. `run_hidden` vaqt tugaganda faqat bitta jarayonni yopadi, bolalarini emas. Shuning uchun o'rnatuvchilar u bilan ishga tushirilmaydi.
3. MSI'ga `/norestart` har doim beriladi: usiz `/quiet` kompyuterni ogohlantirmasdan qayta yuklashi mumkin.
4. `QuietUninstallString` Microsoft hujjatida yo'q, u keng tarqalgan odat. Bor deb hisoblanmaydi, bo'lsa ishlatiladi.
5. Ishlab chiqish kompyuterida 51 ta mashina darajasidagi dasturdan 32 tasida o'chirish usuli avtomatik topildi. Qolganlari asosan drayver, Office, Visual Studio va brauzerlar.
   Demak, `manual` holati kam uchraydigan emas, u to'liq ishlangan oyna bo'lishi kerak.
6. O'quvchi yoza oladigan papkadagi fayl SYSTEM nomidan ochilmaydi va ishga tushirilmaydi. So'rovdagi fayl avval himoyalangan nusxaga aylanadi, tekshiruv shundan keyin.

### G.4 winget

1. O'qituvchi kompyuterida winget bo'lmasligi mumkin (LTSC, eski Windows 10): sahifaning qolgan qismi usiz ham ishlaydi.
2. `search` va `list`da JSON yo'q. Chiqish tili Windows tiliga bog'liq, shuning uchun sarlavha so'zlari emas, ustun joylari ishlatiladi.
3. Birinchi qidiruv ombor yangilangani uchun 23 soniya oldi. Oyna muzlab qolmasligi kerak.
4. `download` o'rnatuvchi yoniga manifest yozadi. Bu Microsoft sahifasida aytilmagan, winget 1.30 da sinab ko'rilgan: fayl bo'lmasa, tushunarli xato chiqadi.

### G.5 Windows cheklovlari

1. `NoControlPanel` ishlatilmaydi: u Sozlamalar ilovasini ham butunlay yopadi.
2. Windows Installer butunlay o'chirilmaydi (`DisableMSI`): u masofadan o'rnatishni ham to'sadi.
3. `.msi` taqiqi `applocker.rs`da bor, qayta yozilmaydi. AppLocker `APPLOCKER_OK` = `false` tufayli o'chiq, uni faqat 9.4 natijasi yoqadi.
4. `Wallpaper` va `WallpaperStyle` qiymat nomlari Microsoft sahifasida yozilmagan: 9.3 dan oldin kodga kirmaydi.
5. Fon rasmi `DATA_DIR\bin\` ichiga qo'yilmaydi: `update.rs::clean` u yerdagi begona narsalarni o'chiradi. `DATA_DIR`ning qolgan qismini esa o'quvchi o'qiy olmaydi, shuning uchun alohida
   `public\` papkasi kerak. Fayl kirish paytida topilmasa, ish stoli rasmsiz qoladi.
6. Parol oynasi yopilgach, admin ham o'quvchi hisobida turib "Administrator nomidan" ocholmaydi: u o'z hisobiga kiradi. Bu yo'riqnomada aytiladi.
7. Cheklovlar administrator huquqli o'quvchini to'xtatmaydi. Shuning uchun 11.5 ogohlantirishi 11.2 bilan birga chiqadi, keyinga qoldirilmaydi.
8. `format` = 2 siyosatni eski agentlar rad etadi: avval kompyuterlar yangilanadi, keyin cheklov yoqiladi.

## Manbalar

- winget va SYSTEM hisobi: <https://learn.microsoft.com/en-us/windows/package-manager/winget/troubleshooting>
- `winget download`: <https://learn.microsoft.com/en-us/windows/package-manager/winget/download>
- Sozlamalar sahifalari: <https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-settings>
- Fon rasmi: <https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-controlpaneldisplay>,
  <https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-desktop>
- `NoControlPanel`: <https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-controlpanel>
- Store: <https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-windowsstore>
- Ctrl+Alt+Del: <https://learn.microsoft.com/en-us/windows/client-management/mdm/policy-csp-admx-ctrlaltdel>
- UAC: <https://learn.microsoft.com/en-us/windows/security/application-security/application-control/user-account-control/settings-and-configuration>
- MSI kodlari va parametrlari: <https://learn.microsoft.com/en-us/windows/win32/msi/error-codes>,
  <https://learn.microsoft.com/en-us/windows/win32/msi/standard-installer-command-line-options>
