# Reliz tartibi

Bu ro'yxat yangi versiyani chiqaradigan odam uchun. Buyruqlar repozitoriy ildizida, Windows'da (MSVC) bajariladi.

## Bir marta tayyorlanadi

- [ ] Reliz kaliti: `cargo xtask release-keygen --out <repozitoriydan tashqaridagi fayl>`, ochiq qismi `consts.rs`dagi `RELEASE_PK`da (B-4).
- [ ] Kod imzolash sertifikati Windows sertifikatlar omborida, uning SHA-1 izi `LINOR_SIGN_CERT` muhit o'zgaruvchisida (B-8).
- [ ] Kengaytma do'konlarda tasdiqlangan, identifikatorlar `consts.rs`da (B-6).

## Har reliz

1. Versiya: `cargo xtask set-version <x.y.z>`.
2. Hosil qilinadigan fayllar: `cargo xtask gen-ts`, `cargo xtask translit`, `cargo xtask licenses`. `git diff` faqat kutilgan
   o'zgarishlarni ko'rsatadi.
3. Tekshiruv: `powershell -File scripts/check.ps1` oxirida `OK` chiqadi.
4. O'zgarishlar commit qilinadi: keyingi qadamlar toza ishchi nusxada bajariladi.
5. Yig'ish va imzolash. `LINOR_SIGN_CERT` berilgan bo'lsa, buyruqlar `.exe` fayllarni o'zi imzolaydi:

   ```
   cargo xtask package-student
   cargo xtask package-teacher
   cargo xtask package-update --key <reliz kaliti>
   pnpm --filter linor-guard zip
   ```

6. Imzo tekshiriladi: har o'rnatuvchining "Xususiyatlar" oynasida "Raqamli imzolar" varag'i bor.
7. Sinov, toza Windows 11 Enterprise yoki Education kompyuterida:
   - [ ] toza o'rnatish: `docs/manual/admin.md`ning 2–5-bo'limlari;
   - [ ] oldingi versiyadan `.lnrpkg` orqali yangilash, xona va siyosat saqlanadi;
   - [ ] qulflash, namoyish, bloklangan sayt, muzlatish va eritish;
   - [ ] o'chirishdan keyin internet cheklovsiz ishlaydi.
8. Natijalar `docs/TESTLOG.md`ga yoziladi. Jiddiy xato topilsa, 1-qadamdan yangi versiya bilan boshlanadi.
9. Teg: `git tag v<x.y.z>` va `git push origin v<x.y.z>`.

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
