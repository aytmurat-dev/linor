# Reliz tartibi

Bu ro'yxat yangi versiyani chiqaradigan odam uchun. Buyruqlar repozitoriy ildizida, Windows'da (MSVC) bajariladi.

## Bir marta tayyorlanadi

- [ ] Ikkita reliz kaliti, asosiy va zaxira (B-4): `cargo xtask release-keygen --out <repozitoriydan tashqaridagi fayl>` ikki
  marta bajariladi. Ochiq qismlari `consts.rs`dagi `RELEASE_PKS`da: avval asosiysi. Birinchi sinfga o'rnatishdan OLDIN
  qilinadi: keyin qo'shilgan kalitni eski kompyuterlar tanimaydi.
- [ ] Har kalit fayli ikki nusxada, ikki joyda, doim ulangan bo'lmagan tashuvchida turadi. Zaxira kalit asosiysidan alohida
  saqlanadi. Parollar fayllar bilan birga yozib qo'yilmaydi.
- [ ] Kod imzolash sertifikati Windows sertifikatlar omborida, uning SHA-1 izi `LINOR_SIGN_CERT` muhit o'zgaruvchisida (B-8).
- [ ] Kengaytma do'konlarda tasdiqlangan, identifikatorlar `consts.rs`da (B-6).

## Har reliz

1. Versiya: `cargo xtask set-version <x.y.z>`. Oldingi tegdan beri `apps/student/launcher` yoki u ishlatadigan
   `linor-win` kodi o'zgarganmi: `git diff --stat v<oldingi> -- apps/student/launcher crates/linor-win`? Launcher `.lnrpkg`
   bilan yangilanmaydi. Yangi agentga yangi launcher kerak bo'lsa, `consts.rs`dagi `MIN_LAUNCHER` oshiriladi va reliz
   izohida "har kompyuterda o'rnatuvchi ishga tushiriladi" deb yoziladi.
   Yangi Rust kerak bo'lsa, `rust-toolchain.toml`dagi raqam oshiriladi. `libraries` ishidagi (GitHub Actions) ogohlantirishlar
   ko'riladi: tuzatishi bor kutubxona yangilanadi.
2. Hosil qilinadigan fayllar: `cargo xtask gen-ts`, `cargo xtask translit`, `cargo xtask licenses`. `git diff` faqat kutilgan
   o'zgarishlarni ko'rsatadi.
3. Tekshiruv: `powershell -File scripts/check.ps1` oxirida `OK` chiqadi.
4. O'zgarishlar commit qilinadi: keyingi qadamlar toza ishchi nusxada bajariladi.
5. Yig'ish va imzolash. Buyruqlar `.exe` fayllarni o'zi imzolaydi va imzoni tekshiradi. `RELEASE_PKS` bo'sh,
   `LINOR_SIGN_CERT` berilmagan, kalit begona yoki commit qilinmagan o'zgarish bo'lsa, ular to'xtaydi. `--unsigned` faqat
   sinov uchun: bunday fayl sinfga berilmaydi. CI ham faqat shunday fayl yig'adi (`packages-unsigned`):

   ```
   cargo xtask package-student
   cargo xtask package-teacher
   cargo xtask package-update --key <reliz kaliti>
   pnpm --filter linor-guard zip
   ```

   `dist/SHA256SUMS`da har faylning xeshi va u yig'ilgan commit turadi.

6. Imzo tekshiriladi: har o'rnatuvchining "Xususiyatlar" oynasida "Raqamli imzolar" varag'i bor.
7. Sinov, toza Windows 11 Enterprise yoki Education kompyuterida (virtual mashina ham bo'ladi, "snapshot" bilan). CI
   o'rnatuvchini Windows Server'da oxirigacha yurgizadi, lekin u yerda Keyboard Filter va UWF yo'q, shuning uchun bu
   qadamlar qo'lda bajariladi:
   - [ ] toza o'rnatish: `docs/manual/admin.md`ning 2–5-bo'limlari; chiqish kodi `3010` yoki `0`, qayta yuklashdan keyin
     `Get-Service LinorAgent` ishlayapti, `Get-ScheduledTask LinorWatchdog` bor, qulf paytida Alt+Tab va Win ishlamaydi;
   - [ ] oldingi reliz o'rnatuvchisidan keyin ustiga yangisi: chiqish kodi `0`, kompyuter qayta tasdiq so'ramaydi, siyosat
     saqlanadi, `C:\ProgramData\Linor\Student\previous.txt`da oldingi raqam turadi;
   - [ ] o'qituvchi paketi toza va oldingi versiya ustiga: ilova ochiladi, xonalar va jurnal joyida;
   - [ ] oldingi versiyadan `.lnrpkg` orqali yangilash, xona va siyosat saqlanadi;
   - [ ] qulflash, namoyish, bloklangan sayt, muzlatish va eritish;
   - [ ] o'chirishdan keyin internet cheklovsiz ishlaydi.
8. Natijalar va `dist/SHA256SUMS` mazmuni `docs/TESTLOG.md`ga yoziladi. Jiddiy xato topilsa, 1-qadamdan yangi versiya bilan boshlanadi.
9. Teg: `git tag v<x.y.z>` va `git push origin v<x.y.z>`. Teg `SHA256SUMS`dagi commitga qo'yiladi. CI shu tegni ham
   tekshiradi: u yashil bo'lmaguncha fayllar tarqatilmaydi.
10. Arxiv: shu relizning o'rnatuvchilari, `.lnrpkg` va `SHA256SUMS` saqlab qo'yiladi. Orqaga qaytish uchun oldingi reliz
    fayllari kerak bo'ladi.

## Versiyalar mosligi

- N versiyali o'qituvchi ilovasi N-1 versiyali agent bilan ishlashi shart: yangi buyruqni eski agent "Kompyuterdagi versiya
  bu amalni bilmaydi" deb rad etadi, eski buyruqlar esa ishlayveradi.
- Avval o'qituvchi ilovalari, keyin o'quvchi kompyuterlari yangilanadi. Agent ilovadan yangi bo'lsa, "Kompyuterlar" sahifasi
  buni aytadi.
- Windows cheklovlari yoqilgan siyosat 2-formatda chiqadi, 0.9.1 va undan eski agent uni rad etib, oldingisi bilan
  ishlayveradi. Tartib: avval o'qituvchi ilovalari, keyin o'quvchi kompyuterlari, cheklovlar esa eng oxirida yoqiladi. Cheklovsiz siyosat
  1-formatda qoladi va eski agentga ham boradi.
- Protokolga faqat ixtiyoriy maydon qo'shiladi. Eski tomon tushunmaydigan o'zgarish bo'lsa, u reliz izohiga yoziladi.

## Nosoz relizni qaytarish

Ishga tushmaydigan agentni launcher o'zi oldingi versiyaga qaytaradi. Ishlab turgan, lekin noto'g'ri versiyani esa orqaga
qaytarib bo'lmaydi: kompyuterlar faqat o'zinikidan yangi raqamni qabul qiladi. Shuning uchun:

1. Oldingi tegdan shoxcha: `git switch -c hotfix v<oldingi>`.
2. Versiya nosoz relizdan bitta katta: 0.10.0 nosoz bo'lsa, 0.10.1. Kerak bo'lsa tuzatma ham shu yerga qo'shiladi.
3. "Har reliz" qadamlari to'liq bajariladi va paket odatdagidek tarqatiladi.
4. Tarmoqqa chiqa olmaydigan kompyuterda arxivdagi oldingi o'rnatuvchi: `linor-student-setup.exe install --force`.

O'qituvchi ilovasini qaytarish tartibi: `docs/manual/admin.md`, 10-bo'lim.

## Kalit yo'qolsa yoki o'g'irlansa

1. Zaxira kalit bilan yangi reliz imzolanadi. Unda `RELEASE_PKS`: zaxira kalit (endi asosiy) va yangi zaxira kalit.
   Yo'qolgan yoki o'g'irlangan kalit ro'yxatdan chiqadi.
2. Bu paket hamma kompyuter va ilovaga yetkaziladi. O'g'irlangan bo'lsa, shoshilinch: eski kalitni yangilanmagan
   kompyuterlar hali ham qabul qiladi.

## Reliz fayllari

| Fayl | Qayerdan |
| --- | --- |
| o'quvchi o'rnatuvchisi `linor-student-setup.exe` | `dist/student/` |
| yangilash paketi `.lnrpkg` | `dist/update/` |
| o'qituvchi o'rnatuvchisi | `dist/teacher/` |
| kengaytma `linor-guard-<x.y.z>.zip` (do'konlarga) | `dist/extension/` |
| rele serveri | `deploy/relay/` |
| yo'riqnomalar | `docs/manual/`, `docs/privacy/notice.md` |
| uchinchi tomon litsenziyalari | `THIRD_PARTY.md` |

Reliz kaliti, sertifikat va tashkilot zaxiralari hech qachon reliz fayllariga, repozitoriyga yoki chatga qo'shilmaydi.
