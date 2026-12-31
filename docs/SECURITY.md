# Xavfsizlik: tahdidlar va himoya

Bu hujjat Linor nimadan himoya qilishini va nimadan himoya **qilmasligini** aytadi. Har bo'limda uchta narsa bor:
nima bo'lishi mumkin, nima himoya qiladi, nima ochiq qoladi.

Holat belgilari: **tayyor** — kod yozilgan va avtomatik testlari bor; **sinalmagan** — haqiqiy sinf kompyuterida
odam hali tekshirmagan (`docs/BLOCKERS.md`); **keyin** — hali yozilmagan.

## Asosiy qoidalar

- Har ulanish ikki tomonning ochiq kaliti bilan tasdiqlanadi va shifrlanadi (iroh, QUIC). Agent buyruqni faqat
  tashkilot kaliti imzolagan ruxsatnoma bilan qabul qiladi (D.4, D.6).
- Kompyuterni doimiy o'zgartiradigan buyruqlar (siyosat, muzlatish, yangilash, xona hujjati, ro'yxatlar) faqat
  mahalliy tarmoqda ishlaydi. Ularning hujjatini tashkilot kaliti yoki yordamchi adminning Boshqaruv kaliti imzolaydi;
  oddiy o'qituvchi ilovasi tayyor imzolangan hujjatni faqat yetkazadi. Internet endpoint'ida bu protokol (`linor/admin/1`) umuman yo'q. Tayyor:
  `cargo test -p linor-agent net_matrix`.
- Klaviatura bosishlari, parollar va clipboard yig'ilmaydi. Ekran ko'rilayotganda tray belgisi sariq bo'ladi, boshqarilayotganda butun
  ekran atrofida qizil ramka turadi.
- Ekran tasvirlari diskka yozilmaydi: ular faqat o'qituvchi ilovasining xotirasida turadi.

## 1. Foydalanuvchi sessiyasidagi SYSTEM jarayoni (helper)

Eng katta hujum yuzasi. `linor-helper.exe` SYSTEM huquqi bilan o'quvchining sessiyasida ishlaydi, chunki qulf oynasi va
ekran tasviri boshqacha ishonchli bo'lmaydi.

- **Nima bo'lishi mumkin:** o'quvchi dasturi helper'dagi xato orqali SYSTEM huquqini olishga urinadi.
- **Himoya:** helper `Default` desktopida oyna, dialog yoki tray belgisi ochmaydi; yagona oynasi alohida, har safar
  tasodifiy nomli `LinorLock-…` desktopida va matn kiritish maydoni yo'q. U fayl ochmaydi, dastur ishga tushirmaydi, tarmoqqa chiqmaydi. Buyruqni
  faqat agentning pipe'idan oladi: nomi har safar tasodifiy, ikkala tomon bir-birining jarayon raqami va fayl yo'lini
  tekshiradi, tarmoqdan ulanish rad etiladi.
- **Qulfni chetlab o'tish:** qulf paytida o'quvchining dasturlari ishlab turadi va ekranni `Default` desktopiga qaytarishga
  urinishi mumkin. Helper har 20 ms da qulfni tiklaydi, klaviatura va sichqonchani bloklaydi. Bunday dastur bo'lsa yoki
  qulf ko'rinmasa, o'qituvchi kartochkada "Qulf ekrani ko'rinmayapti" yozuvini ko'radi. CI mashinasida har 5 ms da
  qaytaradigan sinov dasturi ish stolini vaqtning 37–48 foizida ko'rsatib turdi (`scripts/windows-smoke.ps1`dagi `Fight`):
  bunday o'quvchi ekranni ko'ra oladi. Sinf kompyuterida va kiritish bloklanishi bunda qanchalik ushlashi o'lchanmagan.
- **Boshqa ish stoli:** o'quvchining dasturi alohida ish stoli (desktop) ochib, unga o'tsa, u yerdan rasm olib bo'lmaydi.
  Helper har soniyada tekshiradi, o'quvchini `Default`ga qaytaradi va kartochkada ogohlantiradi. O'z ish stolini
  ochadigan imtihon dasturlari (masalan, Safe Exam Browser'ning shu rejimi) bunda ishlamaydi.
- **Rasmdan yashirilgan oyna:** har qanday dastur o'z oynasini ekran rasmidan chiqarib tashlay oladi
  (`SetWindowDisplayAffinity`) va buni tashqaridan bekor qilib bo'lmaydi. Kartochkada ogohlantirish chiqadi, dastur nomi
  jurnalga yoziladi. Rasmda oynaning o'zi ko'rinmaydi.
- **Imtihonda nusxalash:** bufer har soniyada tozalanadi, Win+V tarixi imtihon davomida Windows siyosati bilan o'chiriladi va
  keyin avvalgi holatiga qaytariladi (haqiqiy kompyuterda sinalmagan). Boshqa dastur buferni band qilib tursa,
  o'qituvchi ogohlantiriladi.
- **Masofaviy ish stoli (Remote Desktop):** Linor faqat kompyuter oldidagi odamni ko'radi va qulflaydi. Shuning uchun u
  o'chirilgan bo'lishi shart; o'rnatuvchi yoqilganini ko'rsa, ogohlantiradi.
- **Ochiq qoladi:** Windows'ning o'zidagi yoki helper'dagi hali noma'lum xato. Helper kodi o'zgarganda shu bo'lim
  qayta o'qiladi.

## 2. Foydalanuvchi yoza oladigan papkalar

- **Nima bo'lishi mumkin:** o'quvchi `C:\LinorData` yoki profilida havola (junction) qo'yib, SYSTEM jarayonini begona
  faylni o'zgartirishga majbur qiladi.
- **Himoya:** agent, helper va launcher bunday joylarni ochmaydi, yozmaydi va o'chirmaydi (A.5 ning 7-bandi). Yagona istisno
  — `C:\LinorData` papkasining o'zini yaratish va huquqlarini qo'yish. Agentning fayllari `Program Files` va
  `ProgramData`da, u yerga oddiy foydalanuvchi yoza olmaydi.
- **Ochiq qoladi:** administrator huquqli o'quvchi hamma himoyani olib tashlay oladi. O'quvchi hisobi oddiy
  foydalanuvchi bo'lishi shart.

## 3. Ishonchsiz UI

- **Nima bo'lishi mumkin:** o'quvchi `linor-ui.exe` jarayonini o'chiradi yoki uning o'rniga yolg'on so'rov yuboradi.
- **Himoya:** agent UI'ga ishonmaydi va har so'rovni o'zi tekshiradi; o'chirilgan UI qayta ishga tushiriladi. Qulf
  UI'ga emas, helper'ga tayanadi.
- **Ochiq qoladi:** kirish oynasi va namoyish oynasi **kafolat emas**, faqat qulay to'siq: o'quvchi ularni bir necha soniyaga
  yopa oladi.

**Internet orqali namoyish:** ekranni bitta kompyuter olib, qolganlariga tarqatadi va u kompyuter o'quvchi qo'lida. Har bir
rasm bo'lagini o'qituvchi ilovasi imzolaydi, qabul qiluvchi kompyuter imzosiz yoki boshqa namoyishdan olingan bo'lakni
ko'rsatmaydi. Tarqatuvchi rasmni almashtira olmaydi, faqat to'xtatib qo'ya oladi: ilova "ko'rsatilmoqda" sonini har
kompyuterning o'z javobidan oladi.

## 4. Rele egallab olinsa

- **Nima bo'lishi mumkin:** Linor Relay serverini begona boshqaradi.
- **Himoya:** rele faqat shifrlangan paketlarni uzatadi. U buyruqlarni o'qiy olmaydi, o'zgartira olmaydi va o'zini
  o'qituvchi yoki agent qilib ko'rsata olmaydi, chunki kalitlar unda yo'q.
- **Ochiq qoladi:** u aloqani uzishi yoki kechiktirishi, qaysi manzillar qachon bog'langanini ko'rishi mumkin. Mahalliy tarmoqdagi
  ish relega bog'liq emas; aloqa uzilsa, qulflangan ekranlar 2 daqiqadan keyin ochiladi.
- **Begonalar:** tokensiz o'rnatilgan reledan har kim foydalana oladi, faqat tezligi cheklangan. Token (`?token=...`)
  begonalarni to'sadi, lekin u xonadagi hamma kompyuterga ma'lum va o'quvchiga ruxsat bermaydi.

## 5. O'qituvchi kompyuteri o'g'irlansa

- **Nima bo'lishi mumkin:** begona odam ilovani ochib dars boshlaydi, ekranlarni ko'radi yoki qulflaydi. Xonada internet
  yoqilgan bo'lsa, buni maktabdan tashqarida ham qila oladi.
- **Himoya:** o'qituvchi kaliti Windows hisobiga bog'langan (DPAPI), faylning o'zi boshqa kompyuterda ochilmaydi.
  Tashkilot kaliti Boshqaruv paroli bilan shifrlangan (Argon2id, XChaCha20-Poly1305), shuning uchun parolsiz yangi
  siyosatni imzolab bo'lmaydi. Oson parollar (ketma-ket yoki bir xil belgilar, keng tarqalgan so'zlar) qabul
  qilinmaydi, parolni "Parolni almashtirish" bilan almashtirish mumkin. Yordamchi adminda ham shunday: uning alohida Boshqaruv kaliti o'z paroli bilan
  shifrlangan. Parolsiz ilovaning ulanishida administrator huquqi yo'q, agent uni o'zi tekshiradi.
- **Nima qilish kerak:** o'sha odamning ruxsatnomasini bekor qilish. Bekor qilish ro'yxati tashkilot kaliti bilan imzolangan
  alohida hujjat. U kompyuterlarga mahalliy tarmoqda boradi, internet orqali esa shu ilova o'sha xonaga ulangan bo'lsa
  boradi. Agent uni tekshirib qabul qiladi; "O'qituvchilar" varag'idagi "Ruxsatnomani bekor qilish" shu ro'yxatni
  yangilaydi (tayyor).
- **Internetni tez uzish:** rele serveri o'zingizniki bo'lsa, uni to'xtating: internet yo'li shu zahoti yopiladi, maktab
  tarmog'idagi dars ishlayveradi. Internet kerak bo'lmagan o'qituvchiga ruxsatnomani "Internet orqali ham ulana oladi"
  belgisisiz bering: unda o'g'irlangan noutbuk faqat maktab tarmog'ida ishlaydi (0.9.1 agenti bu belgini bilmaydi).
- **Kalitdan nusxa olingan bo'lsa:** "O'z ruxsatnomamni qayta chiqarish" kalitni almashtirmaydi. Kalitni almashtirish
  yo'li: [admin qo'llanmasi](manual/admin.md#kalitni-almashtirish).
- **Tashkilot egasining noutbuki yoki `.lnrkey` fayli o'g'irlansa:** parol zaif yoki boshqalarga ma'lum bo'lsa, ruxsatnomani
  bekor qilish yetmaydi: o'g'ri tashkilot kalitini ochib, o'ziga yangisini chiqara oladi. `.lnrkey` faylining parolini
  cheksiz terib ko'rish mumkin. `org_key.json` esa shu kompyuterga ham bog'langan (DPAPI): faylning nusxasi boshqa
  kompyuterda ochilmaydi, lekin noutbukning o'zi yoki butun diski olingan bo'lsa, bu to'smaydi.
- **Tashkilot kalitini almashtirish:** oldindan yaratilgan tiklash kaliti (`.lnrrecovery`) kerak. Kompyuterlar uning ochiq
  yarmini xona hujjati bilan oladi va birinchisini saqlab qoladi. Yangi tashkilot kalitini ular faqat eski kalit ham,
  tiklash kaliti ham imzolagan bo'lsa qabul qiladi. O'g'rida ikkinchisi yo'q.
- **Ochiq qoladi:** tiklash kaliti yaratilmagan bo'lsa, uni o'g'ri o'zi yaratib, kompyuterlarni o'ziniki qilib olishi mumkin,
  shuning uchun u tashkilot bilan birga yaratilsin. Kompyuter yangi kalitni olguncha (u yoqilib, egasining ilovasi bilan bir
  tarmoqda turguncha) eskisiga bo'ysunadi. Tiklash fayli yo'qolsa, o'rniga boshqasini yaratib bo'lmaydi. Eski agent
  (0.9.1) bu buyruqni bilmaydi, avval yangilanadi. Bularning hammasida yo'l bitta: yangi tashkilot, har kompyuterda
  `uninstall`, keyin `install`.
- **Joylarni egallab olish:** kompyuterda 16 ta ulanish joyi bor. Bitta kalit ulardan 6 tasini, internet orqali
  kelganlar jami 8 tasini oladi, 2 tasi administrator uchun bo'sh turadi. Shuning uchun o'g'irlangan bitta ruxsatnoma
  bekor qilish ro'yxatining yo'lini to'sa olmaydi. Muddati tugagan yoki bekor qilingan ruxsatnoma ochiq ulanishni ham uzadi.
- **O'quvchilar jurnali:** xonaga ruxsatnomasi bor har bir o'qituvchi maktab tarmog'ida shu kompyuter jurnalini (ismlar,
  saytlar, dasturlar) o'qiy oladi: hisobotlar shunga tayanadi. Internet orqali buni faqat boshlangan dars egasi qila
  oladi. Kompyuter jurnali kim o'qiganini yozadi. Kompyuter holati (kirgan o'quvchi ismi, bloklangan sayt) esa
  internet orqali ham shu xonaning hamma o'qituvchisiga ko'rinadi.
- **Ochiq qoladi:** bekor qilinguncha yoki ruxsatnoma muddati tugaguncha sessiya amallari ishlaydi. Shuning uchun
  o'qituvchi noutbukida Windows paroli va BitLocker yoqilgan bo'lishi kerak.
- **Diskdagi bolalar ma'lumoti:** `teacher.sqlite` shifrlanmagan. BitLocker bo'lmasa, noutbuk yoki uning diskini olgan odam
  o'quvchilar ro'yxati, davomat, PIN xeshlari va saytlar tarixini Windows parolisiz o'qiydi. Shuning uchun haqiqiy o'quvchilar
  kiritilgan har noutbukda BitLocker **majburiy**. O'chirilgan qatorlar fayldan ham o'chadi (`secure_delete`, tozalashdan
  keyin WAL bo'shatiladi).
- **Amallar tarixi** ("Boshqaruv" → "Amallar tarixi") shu ilovada nima ko'rilgani va o'zgartirilganini ko'rsatadi. U o'sha
  noutbukdagi oddiy faylda turadi: kompyuter egasi uni o'zgartira oladi, shuning uchun dalil emas.

## 6. Yordamchi admin yomon niyatli bo'lsa

Yordamchi adminlar ruxsatnomadagi rol bilan beriladi (tayyor); agentdagi chegaralar D.8 bo'yicha.

- **Nima bo'lishi mumkin:** u o'z xonalariga yomon siyosat nashr qiladi yoki raqamni juda katta qilib qo'yib, egasini to'sishga
  urinadi.
- **Himoya:** yordamchi admin imzolagan hujjat raqami saqlanganidan ko'pi bilan 1000 taga oshadi; tashkilot kaliti har doim undan
  katta raqam bera oladi. Bekor qilish ro'yxatini faqat tashkilot kaliti imzolaydi, yordamchi admin unga qo'sha olmaydi ham,
  undan chiqara olmaydi ham.
- **Himoya:** administrator huquqi yordamchining kundalik kalitiga emas, paroli bilan ochiladigan alohida kalitga
  beriladi. Uning noutbukidagi yopiq Boshqaruv bu huquqni bermaydi.
- **Kategoriya ro'yxatlari:** ular imzosiz, lekin imzolangan siyosatda xeshi yoziladi. Agent siyosatdagi xeshga mos
  kelmagan ro'yxatni administratordan ham olmaydi. Istisno: 0.9.0 va undan oldingi siyosat xesh yozmagan, unda ro'yxat
  administratordan olinadi; bir marta qayta nashr qilish yetarli.
- **Iz:** kompyuter jurnali tasdiqlash, nom, siyosat, ro'yxat va xona o'zgarishini kim va qaysi ruxsatnoma bilan
  qilganini yozadi. Yordamchi bekor qilinsa, uning imzosidagi siyosatni egasining ilovasi keyingi ochilishda o'z
  kaliti bilan qayta imzolaydi.
- **Ochiq qoladi:** bekor qilinguncha u ruxsat berilgan xonalarda administrator amallarini bajara oladi.

## 7. O'quvchi kompyuteri o'g'irlansa

- **Nima bo'lishi mumkin:** diskdan agent kaliti, xona siyosati, jurnal (saytlar, dastur nomlari) va shu xonaga yuborilgan
  **o'quvchilarning ismi, sinfi va PIN xeshlari** o'qib olinadi. Xeshdan 4 xonali PIN bir necha daqiqada, 6 xonali PIN
  ancha uzoqroq vaqtda topiladi.
- **Zararni kamaytirish:** "Xonalar" → "Sinflar"da shu xonada o'qiydigan sinflarni belgilang: kompyuterlarga faqat ularning
  o'quvchilari yuboriladi. Belgilanmagan xonaga hamon **butun tashkilot** ro'yxati boradi. Bu tanlov har administratorning
  o'z ilovasida turadi: bir nechta administrator ro'yxat nashr qilsa, har biri belgilashi kerak.
- **Himoya:** bu kalit faqat shu kompyuterni bildiradi: u bilan o'qituvchi bo'lib ko'rinib yoki boshqa kompyuterga
  buyruq berib bo'lmaydi. Tarqatuvchi bo'lish uchun ham dars egasining 4 soatlik, aynan shu kompyuterga berilgan
  imzosi kerak.
- **Nima qilish kerak:** kompyuterni ilovada xonadan chiqarish, PIN ishlatilsa hammaga yangi PIN yaratish. Jurnal saqlash muddatini (`logs.retention_days`)
  keragidan uzoq qilmaslik.
- **Ochiq qoladi:** chiqarish buyrug'i faqat onlayn kompyuterga yetadi. O'g'irlangan kompyuter xona fayllarini saqlab qoladi.

## 8. Tashkilot kaliti zaxirasi yo'qolsa

- **Nima bo'lishi mumkin:** admin kompyuteri buziladi, zaxira fayli yoki uning paroli yo'q.
- **Oqibati:** siyosatni o'zgartirib, yangi kompyuter qo'shib yoki ruxsatnoma berib **bo'lmaydi**. Kompyuterlar eski siyosat
  bilan ishlayveradi. Yagona yo'l — yangi tashkilot yaratib, har kompyuterga qayta o'rnatish. Parolni tiklash yo'li
  ataylab yo'q. Tiklash kaliti (5-bo'lim) bu yerda yordam bermaydi: almashtirishni eski kalit ham imzolashi kerak.
- **Himoya:** ilova eskirgan zaxira haqida ogohlantiradi. Zaxira fayli ikki joyda, paroli alohida saqlanishi kerak.

## 9. Mahalliy tarmoqdagi begona qurilma va adashib tasdiqlangan kompyuter

- **Nima bo'lishi mumkin:** begona noutbuk o'zini xona kompyuteri qilib ko'rsatadi yoki so'rovlar bilan band qiladi.
- **Himoya:** yangi kompyuter faqat administrator tasdig'idan keyin ishlaydi; tasdiqlashda ekrandagi uzun kod (80 bit) solishtiriladi. Topish
  javobi kompyuter kaliti bilan imzolanadi va faqat o'z manzilidan qabul qilinadi. "Tasdiqlangan" degan javobga
  ishonilmaydi: ilova kompyuterdan administrator imzolagan tasdiq hujjatini so'raydi va o'quvchilar ro'yxatini faqat
  shundan keyin yuboradi. Agent topish so'rovlariga soniyasiga ko'pi bilan 5 ta javob beradi.
  Ruxsatnoma ko'rsatmagan ulanishlar jami 32 ta (bitta manzildan 4 ta, rele orqali 16 ta), har biri 256 KiB xotira oladi.
- **Ochiq qoladi:** adashib tasdiqlangan qurilma xona siyosatini, ro'yxatlarni va andozalarni oladi va o'zi haqida yolg'on
  holat yubora oladi. Boshqa kompyuterlarga ta'sir qilmaydi. Uni xonadan chiqarish kerak.

## 10. Soati noto'g'ri kompyuter

- **Nima bo'lishi mumkin:** BIOS batareyasi tugagan kompyuter muddati o'tgan ruxsatnomani qabul qiladi.
- **Himoya:** soat dastur yig'ilgan kundan orqada bo'lsa, agent muddatni o'sha kun bilan solishtiradi va logga
  `clock_invalid` yozadi; ilova kartochkada ogohlantiradi.
  Oxirgi olingan siyosat yoki bekor qilish hujjatining sanasidan oldin tugagan ruxsatnoma ham rad etiladi.
- **Ochiq qoladi:** o'sha sanadan **keyin** tugagan ruxsatnoma bunday kompyuterda hali ishlaydi. Uni ishonchli
  to'xtatish yo'li — bekor qilish. Bekor qilingan ruxsatnoma ro'yxatda muddati tugagandan keyin ham 5 yil turadi.

## 11. Dasturlar nazoratining cheklovlari

Dastur nomi bo'yicha taqiq jarayonni ishga tushgandan keyin yopadi; nomini o'zgartirgan dastur undan o'tadi. Haqiqiy
to'siq — AppLocker, u hozir **sinalmagan** (`APPLOCKER_OK` = `false`, B-1) va yoqib bo'lmaydi. Yoqilganda ham:

1. AppLocker standart holatda **o'chiq**: bunda o'quvchi istalgan ko'chma dasturni ishga tushira oladi.
2. Skriptlar faqat `Script` to'plami yoqilganda cheklanadi. `mshta`, `wscript`, `cscript` va .NET yig'uvchilari
   "Dasturlash rejimi"siz yopiladi; `powershell.exe` va `cmd.exe` ochiq, ularni "Tizim vositalari" to'plami yopadi.
   Do'kon dasturlaridan imzosi borlari ishlaydi, `.msi` faqat administrator uchun ochiq.
3. "Dasturlash rejimi" yoqiq paytda saqlanadigan papkadagi istalgan dastur ishlaydi.
4. Saqlanadigan papka muzlatilmaydi: undagi fayllar qayta yuklashdan keyin ham qoladi.

## 12. Internet nazoratining cheklovlari

- Domenlar DNS orqali bloklanadi. Brauzerda DNS-over-HTTPS siyosat bilan o'chiriladi, 853-port yopiladi. Boshqa
  dasturlarning tashqi DNS'ga (53-port) so'rovi hali to'silmagan (`FW_DNS_TRICK_OK` = `false`, B-1).
- **Ko'chma dastur va tashqi DNS birga hamma sayt qoidasini chetlab o'tadi.** O'z DNS'i bor yoki saytga IP manzil bilan
  ulanadigan dastur Linor proksisidan so'ramaydi, IP bo'yicha ulanish esa umuman filtrlanmaydi. Bunga qarshi hozir faqat
  dastur nomi bo'yicha taqiq bor (11-bo'lim). Muhim imtihonda maktab routerida ham chiquvchi trafikni cheklang.
- Sahifa jurnali o'quvchi hisobida ishlaydigan brauzerdan keladi. U o'qituvchiga yordam beradi, lekin **dalil emas**:
  kompyuterni yaxshi biladigan o'quvchi soxta yozuv yuborishi yoki yozuvni to'xtatishi mumkin.
- Sahifa yo'li bo'yicha qoidalar faqat kengaytma o'rnatilganda ishlaydi (B-6). Kengaytma ishlamayotgan brauzer ochiq bo'lsa,
  kartochkada ogohlantirish chiqadi.
- Chrome, Edge, Firefox, Brave, Vivaldi va Yandex Browser'da kengaytma o'rnatish yopiq (`ExtensionInstallBlocklist = *`),
  chunki do'kondagi bitta VPN hamma qoidani chetlab o'tardi. Maktabga kerakli kengaytmani administrator Windows
  siyosatidagi `ExtensionInstallAllowlist` bilan ochadi. Firefox'da maktabning o'z `ExtensionSettings` qiymati bo'lsa, Linor
  unga tegmaydi: kengaytmalarni taqiqlash maktabning o'ziga qoladi.
- Opera'da ichki VPN bor va u siyosat bilan o'chirilmaydi. Yangi xonada u, Brave, Vivaldi, Yandex Browser va Tor yopiladigan
  dasturlar ro'yxatida turadi. Fayl nomi o'zgartirilsa, bu taqiq ishlamaydi.
- Proksi faqat foydalanuvchi sozlamasida turgan kompyuterda Linor proksini qulflamaydi, aks holda internet yo'qolardi.
  Bunda o'quvchi proksini o'zgartira oladi; kartochkada qizil ogohlantirish chiqadi.
- Ichki `bypass` ro'yxati eng mashhur veb-proksi va VPN saytlarini yopadi, hammasini emas. Kattalar saytlari ro'yxati ilovada
  yo'q, uni administrator import qiladi.
- O'quvchining telefoni yoki o'z interneti bu himoyadan tashqarida.

## 13. O'quvchi kirishining cheklovlari

- Hamma o'quvchi bitta Windows akkauntida ishlaydi. Shuning uchun `C:\LinorData\Students` ichidagi shaxsiy papkalar
  bir-biridan operatsion tizim darajasida **ajratilmagan**: o'quvchi boshqasining papkasini ochishi, o'zgartirishi va
  o'chirishi mumkin.
- PIN'i yo'q o'quvchi nomidan istalgan kishi kira oladi. `seat` rejimida "Ha" javobi tekshirilmaydi.
- Dars vaqtida kirish oynasi faqat dars sinfini ko'rsatadi. PIN rejimida darsdan tashqari paytda oynada shu xonaga
  yuborilgan hamma sinf va ismlar ko'rinadi ("Xonalar" → "Sinflar").
- Kirish oynasi ham shu umumiy sessiyada ochiladi. Oldingi o'quvchi qoldirgan dastur uni taqlid qilib yoki tugmalarni
  yozib olib, keyingi o'quvchining PIN'ini bilib olishi mumkin. PIN hazildan himoya qiladi, bahoni emas. Imtihonda
  o'quvchini kompyuterga o'qituvchining o'zi biriktirsin va kompyuterlar muzlatilgan, dars oldidan qayta yuklangan bo'lsin.
- Yangi PIN 6 xonali (oldin berilgan 4 xonalilar ishlayveradi, ularni qayta yarating): bitta o'quvchi uchun ketma-ket 5 xatodan keyin 60 soniya kutiladi. Kompyuterda
  hamma o'quvchi bo'yicha 10 xatodan keyin ham kutiladi va kutish 10 daqiqagacha o'sadi. Har xato jurnalga yoziladi. Hisob
  xotirada turadi va kompyuterlar orasida umumiy emas.

## 14. Kod bilan ulash

- **Nima bo'lishi mumkin:** tarmoqdagi begona qurilma kodni topib, xona hujjatini oladi yoki o'quvchi kompyuterini soxta
  tashkilotga ulamoqchi bo'ladi.
- **Himoya:** kod 8 belgili, 10 daqiqa ishlaydi; javob kod bilan shifrlangan (Argon2id, XChaCha20-Poly1305), javoblar soni
  cheklangan. Xona hujjatida maxfiy kalit yo'q. Kompyuter baribir administrator tasdig'ini kutadi.
- **Ochiq qoladi:** kod oynasi ochiq paytda uni ko'rgan odam o'z qurilmasini kutish ro'yxatiga qo'sha oladi. Shuning uchun
  tasdiqlashda ekrandagi kod solishtiriladi.

## 15. Dasturlarni masofadan o'rnatish

**Nima o'zgardi.** Ilgari o'quvchi kompyuteriga yangi kod faqat dastur chiqaruvchining reliz kaliti bilan kelar edi. Endi
tashkilot kaliti ham kompyuterda SYSTEM huquqi bilan o'rnatuvchi ishga tushira oladi. Demak, kalit fayli paroli bilan birga
o'g'irlansa, zarar kattaroq: o'g'ri bir tarmoqdagi hamma kompyuterda xohlagan dasturini ishga tushiradi.

- **Kim o'rnata oladi:** topshiriqni faqat tashkilot kalitining o'zi imzolaydi. Yordamchi admin ro'yxatni ko'radi, lekin
  uning kaliti bilan imzolangan topshiriqni kompyuter rad etadi. Imzo har qadam oldidan yana tekshiriladi: kalit almashsa,
  navbatdagi eski topshiriq bajarilmaydi.
- **Qayerdan:** faqat mahalliy tarmoqda; internet yo'lida bu buyruqlar yo'q. Ilovada Boshqaruv paroli kerak va u 5 daqiqa
  harakatsizlikda yopiladi.
- **Tiklash kaliti majburiy:** kompyuter uni bilmasa, o'rnatmaydi va o'chirmaydi. Aks holda o'g'irlangan kalitni almashtirib bo'lmasdi.
- **Nima ishga tushadi:** o'rnatuvchi faylning xeshi imzolangan topshiriqda yozilgan va ishga tushirishdan oldin qayta
  hisoblanadi. Fayl va uning vaqtinchalik papkasi faqat SYSTEM va administratorlarga ochiq. Topshiriqda raqam, vaqt va
  kompyuterlar ro'yxati bor: uni boshqa kompyuterda yoki qayta ishlatib bo'lmaydi (vaqt farqi 24 soatgacha).
- **O'chirish buyrug'i** tarmoqdan kelmaydi: u kompyuterning o'z reyestridan olinadi, faqat oddiy foydalanuvchi o'zgartira
  olmaydigan papkadagi dastur ishga tushiriladi. Linor va Windows qismlari o'chirilmaydi.
- **Iz:** kompyuter jurnali va ilovaning "Amallar tarixi" kim, nimani, qanday natija bilan o'rnatganini yozadi.
- **Ochiq qoladi:** o'rnatuvchining o'zi zararli bo'lsa, Linor buni bilmaydi. Ilova imzoni ko'rsatadi va avval bitta
  kompyuterda sinashni talab qiladi, lekin faylni rasmiy manbadan olish administratorning ishi.
- **Nima qilish kerak:** kalit o'g'irlangan bo'lishi mumkin bo'lsa, tashkilot kalitini almashtiring
  ([admin qo'llanmasi](manual/admin.md#tashkilot-kalitini-almashtirish)). O'g'ri undan oldin o'rnatgan narsa kompyuterda qoladi: ularni
  tekshirish yoki Windows'ni qayta o'rnatish kerak.

## 16. O'quvchining so'rovi va vaqtinchalik kod

- **Nima bo'lishi mumkin:** o'quvchi ruxsat olib, faylni boshqasiga almashtiradi, kodni topmoqchi bo'ladi yoki sinfdoshiga beradi.
- **Himoya:** so'rovdagi fayl avval faqat SYSTEM ocha oladigan nusxaga aylanadi, tekshiruv va o'rnatish shu nusxada bo'ladi.
  Ruxsat bitta so'rovga va bitta faylga (xeshiga) imzolanadi. Kod 8 belgili, 10 daqiqa ishlaydi, 5 xatodan keyin so'rov bekor
  bo'ladi va kod qayta ishlatilmaydi. Kompyuterda kodning o'zi emas, shu so'rovga bog'langan xeshi turadi.
- **Boshqaruv paroli** o'quvchi kompyuterida hech qachon so'ralmaydi.
- **Ochiq qoladi:** agent imzo va nomni ko'rsatish uchun o'quvchi bergan faylni SYSTEM huquqida **o'qiydi** (ishga
  tushirmaydi). Windows'ning shu fayllarni o'qiydigan qismida xato topilsa, u shu yo'ldan ishlatilishi mumkin. Topish javobidagi "so'rov
  bor" belgisi imzosiz: u faqat ilovani so'rashga undaydi, so'rovning o'zi shifrlangan ulanishda olinadi.

## 17. Windows cheklovlari

- **Himoya:** qiymatlar Windows'ning siyosat kalitlariga yoziladi, oddiy foydalanuvchi ularni o'zgartira olmaydi. Avvalgi
  qiymatlar `state\windows_before.json`da turadi va Linor o'chirilganda qaytariladi. Maktabning guruh siyosati qo'ygan qiymat
  almashtirilmaydi. Fon rasmi papkasi (`public\`) o'quvchiga faqat o'qish uchun ochiq.
- **Ochiq qoladi:** administrator huquqli o'quvchiga cheklovlar qo'yilmaydi, ilova bu haqda ogohlantiradi. "Dastur
  o'rnatilmasin" hozir **qisman**: faqat bitta foydalanuvchi uchun o'rnatiladigan va flesh-diskdagi dasturlar ochilaveradi.
  Ularni AppLocker to'sadi, u esa haqiqiy kompyuterda sinalmagani uchun o'chiq. Cheklovlarning o'zi ham Windows 11
  Education'da hali odam tomonidan tekshirilmagan.
- **Eski boshqaruv paneli to'liq yopilmaydi:** Windows Server 2025'da `RestrictCpl` "Dasturlar" va "Tarmoq markazi" sahifalarini
  ochmadi, lekin `ncpa.cpl`, `timedate.cpl` va `inetcpl.cpl` buyruq bilan yozilsa ochiladi. Tarmoq kartasini va soatni o'zgartirish
  uchun baribir administrator huquqi kerak.

## Zaiflik topilsa

Uni ochiq "issue" qilib yozmang: avval dastur egasiga shaxsan xabar bering. Manzil: `crates/linor-core/src/consts.rs`dagi
`SUPPORT_CONTACT`, u Linor Teacher'ning "Dastur haqida" oynasida ham ko'rinadi. Hozircha bo'sh (`docs/BLOCKERS.md`, B-11):
ungacha reliz chiqarilmaydi.
