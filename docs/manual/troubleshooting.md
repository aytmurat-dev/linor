# Linor: nosozliklar

Har bo'limdagi qadamlarni tartib bilan bajaring: birinchilari eng ko'p uchraydigan sabablar.

Shoshilinch holatlar: [butun sinf internetsiz](#butun-sinf-internetsiz-qoldi),
[noutbuk o'g'irlandi](#oqituvchi-noutbuki-ogirlandi-yoki-yoqoldi).

Ko'p joyda "holat buyrug'i" so'raladi. U o'quvchi kompyuterida bajariladi: `Admin` hisobida "Buyruqlar satri"ni (cmd)
administrator nomidan oching va yozing (qo'shtirnoqlari bilan):

```
"C:\Program Files\Linor\Student\linor-student-setup.exe" status
```

U versiya, xona, service holati va kompyuter kodini chiqaradi. Bu yo'riqnomada `linor-student-setup.exe` deb boshlangan
hamma buyruq shu to'liq yo'l bilan yoziladi. Linor o'rnatilmagan kompyuterda fayl faqat o'rnatish fleshkasida bo'ladi.

Loglar: `C:\ProgramData\Linor\Student\logs` (`agent.log.<sana>`, `launcher.log.<sana>`), o'rnatuvchiniki
`C:\ProgramData\Linor\setup.log`, o'qituvchi ilovasiniki `%LOCALAPPDATA%\Linor\Teacher\logs`.

## Bitta kompyuter oflayn

1. Kompyuter yoqilganmi va tarmoq kabeli (yoki Wi-Fi) ulanganmi? Unda biror sayt ochilib ko'rilsin.
2. Boshqa kompyuterlar onlaynmi? Hammasi oflayn bo'lsa, [keyingi bo'limga](#kompyuterlar-umuman-korinmayapti) o'ting.
3. Kompyuterni qayta yoqing va 1 daqiqa kuting.
4. Holat buyrug'ini bajaring:
   - "Linor bu kompyuterda o'rnatilmagan": o'rnatuvchini ishga tushiring;
   - service to'xtagan: o'rnatuvchini qayta ishga tushiring, sozlamalar saqlanadi;
   - holati "xonaga ulanmagan": `import-room` yoki `pair` bilan ulang va ilovada tasdiqlang;
   - holati "tasdiqlanishini kutmoqda": "Boshqaruv" → "Kompyuterlar"da tasdiqlang. U yerda faol bo'lib tursa, Boshqaruvni
     1 daqiqa ochiq qoldiring: ilova tasdiq hujjatini qayta yuboradi. Yordam bermasa, kompyuterni ro'yxatdan olib tashlab,
     qayta paydo bo'lgach tasdiqlang.
5. Kompyuter soati to'g'rimi? Kompyuterda "Kompyuter soati noto'g'ri" belgisi chiqsa, soatni tuzating. Har yoqilganda adashsa, BIOS batareyasini
   almashtiring.

## Kompyuterlar umuman ko'rinmayapti

1. O'qituvchi kompyuteri shu maktab tarmog'idami? Telefon tarqatgan yoki mehmonlar uchun ochilgan Wi-Fi mos kelmaydi.
2. **Boshqa subnet yoki VLAN.** O'qituvchi va o'quvchi kompyuterlarining IP manzillarini solishtiring (`ipconfig`). Boshlari
   farq qilsa (masalan `10.1.5.x` va `10.1.9.x`), "Boshqaruv" → "Kompyuterlar" → "Boshqa tarmoqdagi kompyuterlar"ga
   o'quvchi kompyuterlari manzilini yozing, masalan `10.1.5.0/24`, saqlang va "Qidirish"ni bosing. Bu ham yordam bermasa, tarmoq mutaxassisi ikki tarmoq
   orasida UDP ulanishga ruxsat berishi kerak.
3. **Wi-Fi'da qurilmalar bir-biridan ajratilgan.** Bunday tarmoqda internet ishlaydi, lekin kompyuterlar bir-birini
   ko'rmaydi. O'qituvchi kompyuterini kabel bilan ulang yoki routerda "client isolation" ("AP isolation") sozlamasini
   o'chiring.
4. **Ichki tarmoq odatdagi manzillarda emas.** Linor faqat ichki tarmoq manzillaridan ulanishni qabul qiladi (`10.x.x.x`,
   `172.16.x.x`–`172.31.x.x`, `192.168.x.x`). Maktab boshqa manzil ishlatsa, har o'quvchi kompyuterida administrator nomidan:

   ```
   linor-student-setup.exe set-lan-ranges 192.0.2.0/24
   ```

   Misoldagi manzil o'rniga o'z tarmog'ingiznikini yozing. Bu buyruq avvalgi ro'yxatni almashtiradi.
5. **Antivirus yoki begona firewall.** Uni o'qituvchi kompyuterida vaqtincha o'chirib tekshiring. Sabab shu bo'lsa, Linor
   Teacher'ga ruxsat qo'shing va himoyani qayta yoqing.
6. Xona internet orqali ulangan bo'lsa, siz mahalliy tarmoqda emassiz: siyosat, muzlatish va yangilash ishlamaydi.

## Kod bilan ulanmayapti

1. Ilovadagi kod oynasi ochiq va vaqti tugamaganmi? Oyna yopilsa kod ishlamaydi.
2. Kodda `I`, `O`, `0`, `1` bo'lmaydi: `L`, `Q`, `2`, `7` kabilarga o'xshatmang.
3. Ikkala kompyuter bitta subnetda bo'lishi shart. Boshqa subnetda `.lnrroom` faylidan foydalaning.

## Xona band

1. Yozuvda xonadagi o'qituvchining ismi turadi. U bilan gaplashing: xonadan chiqishni unutgan bo'lishi mumkin.
2. Uning kompyuteri o'chgan yoki tarmoqdan uzilgan bo'lsa, 2 daqiqa kuting: xona o'zi bo'shaydi.
3. Javob bo'lmasa, administrator yoki yordamchi admin "Majburiy egallash"ni bosadi. Avvalgi o'qituvchi xonadan chiqariladi.

## Saytlar ochilmayapti

Bitta sayt yopiq bo'lsa:

1. Sahifada "yopiq" degan Linor yozuvi bormi yoki "Saytlar" → "Bloklangan urinishlar"da sabab ko'rinadimi? Sabab dars
   qoidasi bo'lsa, uni panelda olib tashlang. Xona qoidasi bo'lsa, administrator "Xona siyosati"da ruxsat beradi.
2. Sahifaning bir qismi (rasm, video) yuklanmasa, u boshqa domenda turadi. "Bloklangan urinishlar"dan o'sha nomni toping.
3. "Faqat ruxsat etilganlar" rejimi yoqilib qolmaganmi?
4. Ruxsatdan keyin ham ochilmasa, brauzerni to'liq yopib oching.

Hech qaysi sayt ochilmasa:

1. Boshqa kompyuterda internet bormi? Yo'q bo'lsa, muammo maktab internetida.
2. Faqat bitta kompyuterda bo'lsa, uni qayta yoqing. Agent ishlamayotgan bo'lsa, "Linor ishlamay qolsa, internet ham
   yopilsin" sozlamasi internetni ataylab to'xtatadi: holat buyrug'ini bajaring, keyin o'rnatuvchini qayta ishga tushiring.
3. Hamma kompyuterda bo'lsa, "Xona siyosati" → "Texnik sozlamalar" → "DNS serverlar"ni tekshiring. Bo'sh qoldirib, qayta nashr qiling.

## Butun sinf internetsiz qoldi

1. O'qituvchi kompyuterida internet bormi? Unga Linor qoidalari ta'sir qilmaydi. Yo'q bo'lsa, muammo maktab internetida.
2. Kartochkalar "Onlayn" bo'lsa, agentlar ishlayapti. Xonadan chiqing: vaqtinchalik qoidalar ("Faqat ruxsat etilganlar") olib
   tashlanadi. Yordam bermasa, administrator "Xona siyosati" → "Texnik sozlamalar" → "DNS serverlar"ni bo'sh qoldirib, qayta nashr
   qiladi. Bular internetsiz ham, maktab tarmog'ida ishlaydi.
3. Kartochkalar oflayn bo'lsa, bitta kompyuterda holat buyrug'ini bajaring va
   [keyingi bo'limga](#agent-ishga-tushmayapti) qarang.
4. **Tez tiklash.** Dars kutib turmasa, Linor'ni har kompyuterda vaqtincha oling:

   ```
   linor-student-setup.exe uninstall --keep-data
   ```

   DNS serverlar, firewall va brauzer sozlamalari avvalgi holiga qaytadi. Kompyuter kodi va xonasi saqlanadi: sabab
   topilgach o'rnatuvchini ishga tushirish yetarli. Ungacha kompyuterda **hech qanday cheklov yo'q**.
5. Muzlatilgan kompyuterda o'chirib bo'lmaydi: avval [muzlatishni yeching](#muzlatib-yoki-eritib-bolmayapti).
6. O'chirilgandan keyin ham internet bo'lmasa, PowerShell'da (administrator) DNS'ni tarmoqning o'ziga qaytaring:

   ```
   Get-NetAdapter | Set-DnsClientServerAddress -ResetServerAddresses
   ```

   Maktabda DNS serverlar qo'lda yoziladigan bo'lsa, keyin ularni qayta yozing.

Bu xavf maktabga to'g'ri kelmasa, "Xona siyosati"da "Linor ishlamay qolsa, internet ham yopilsin" belgisini olib tashlang:
nosoz agent internetni to'xtatmaydi, lekin uni ishdan chiqargan o'quvchi qoidalardan qutuladi.

## Agent ishga tushmayapti

Belgisi: kompyuter yoqilgan, tarmoqda, lekin ilovada oflayn; holat buyrug'ida service `running` emas.

1. Kompyuterni qayta yoqing. Yangilanishdan keyin boshlangan bo'lsa, u eski versiyaga o'zi qaytadi: 15 daqiqa kuting.
2. `launcher.log`ning oxirini o'qing. `crash_loop` yoki `agent is not running` takrorlansa, agent yiqilyapti; sababi o'sha
   vaqtdagi `agent.log`da `ERROR` qatorida.
3. Antivirus `C:\ProgramData\Linor\Student\bin` ichidagi faylni o'chirmaganini tekshiring. O'chirgan bo'lsa, istisno qo'shing.
4. Diagnostika faylini oling (`linor-student-setup.exe diag`), keyin fleshkadagi o'rnatuvchini ishga tushiring: dasturlar qayta
   yoziladi, xona va kod saqlanadi.
5. Yordam bermasa, `uninstall` (ma'lumotlari bilan), keyin xona fayli bilan `install`. Kompyuter yangi kod bilan chiqadi va qayta
   tasdiqlanadi; eski yozuvini ro'yxatdan olib tashlang.

Jurnal bazasi buzilgan bo'lsa, agent o'zi yangisini ochadi, eskisi yonida `.bad` nomi bilan qoladi: hech narsa qilish shart emas.

## Rele ishlamayapti

Belgisi: maktab tarmog'ida hammasi ishlaydi, uydan yoki boshqa tarmoqdan hech qaysi kompyuterga ulanib bo'lmaydi.

1. Maktabdagi darsga bu ta'sir qilmaydi. Internet orqali ketayotgan darsda qulflangan ekranlar 2 daqiqadan keyin ochiladi.
2. Brauzerda `https://<rele manzili>/ping`ni oching. Javob bo'lsa, rele ishlayapti: o'qituvchining o'z internetini tekshiring.
3. Sertifikat xatosi chiqsa yoki javob bo'lmasa, server egasiga xabar bering. U `systemctl status linor-relay`,
   `journalctl -u linor-relay -n 50` va diskdagi bo'sh joyni ko'radi; yangilanishdan keyin buzilgan bo'lsa, oldingi versiyaga
   qaytadi (`deploy/relay/README.md`, "Yangilash").
4. Manzil o'zgarsa, uni "Boshqaruv" → "Internet orqali"da saqlang. Kompyuterlar yangisini faqat maktab tarmog'ida oladi.

## O'qituvchi noutbuki o'g'irlandi yoki yo'qoldi

Shu kunning o'zida, shu tartibda:

1. **Ruxsatnomani bekor qiling:** "Boshqaruv" → "O'qituvchilar" → o'sha odam → "Ruxsatnomani bekor qilish".
2. **Ro'yxatni kompyuterlarga yetkazing:** maktab tarmog'ida o'sha odam dars o'tgan har xonani ilovada oching, kompyuterlar yoqilgan
   bo'lsin. O'chiq turgani ro'yxatni keyingi yoqilganda, istalgan o'qituvchi ilovasidan oladi.
3. **Internet yo'lini yoping:** xonada internet yoqilgan va rele o'zingizniki bo'lsa, uni ro'yxat yetib borguncha to'xtating
   (`sudo systemctl stop linor-relay`). Rele begonaniki bo'lsa, "Internet orqali"da xonalarni o'chiring.
4. Wi-Fi parolini almashtiring: o'g'irlangan noutbuk maktab tarmog'iga kira olmasin.
5. O'quvchilar PIN bilan kirsa, yangi PIN'lar yarating. Noutbukda BitLocker bo'lmagan bo'lsa, undagi ismlar, davomat va saytlar
   tarixi begona qo'lda: maktab rahbariga ayting.
6. O'qituvchiga yangi noutbukda yangi ruxsatnoma bering.

**Tashkilot egasining noutbuki bo'lsa,** qo'shimcha:

1. Boshqa kompyuterda Linor Teacher'ni o'rnatib, "Zaxiram bor"ni tanlang va eski kompyuter yo'qolgani haqidagi savolga "ha"
   deb javob bering. Yuqoridagi 2–4-qadamlarni bajaring.
2. Boshqaruv paroli uzun va hech kimga ma'lum bo'lmasa, shu yetadi. Parol oson, noutbukka yopishtirilgan yoki `.lnrkey` bilan birga
   yozilgan bo'lsa, o'g'ri tashkilot kalitini ochib, o'ziga ruxsatnoma chiqara oladi. Parolni almashtirish bunga **yordam bermaydi**:
   [tashkilot kalitini almashtiring](admin.md#tashkilot-kalitini-almashtirish).
3. Tiklash kaliti oldindan yaratilmagan bo'lsa, kalitni almashtirib bo'lmaydi: yangi tashkilot yarating va har kompyuterda
   `uninstall`, keyin yangi xona fayli bilan `install` bajaring.

## Kartochkada qizil yozuv chiqdi

- **"Qulf ekrani ko'rinmayapti"**: o'quvchi qulfni chetlab o'tayotgan bo'lishi mumkin. Kompyuter oldiga boring va
  o'quvchi o'zi olib kelgan dasturni yoping. Takrorlansa, kompyuterni qayta yoqing.
- **"Linor yordamchi dasturi ishlamayapti"**: antivirus `linor-helper.exe` faylini to'xtatmaganini tekshiring, keyin
  o'rnatuvchini qayta ishga tushiring.
- **"Sayt cheklovi ishlamayapti", 53-portni boshqa dastur band qilgan**: o'quvchi ochgan dasturni Linor o'zi yopadi va jurnalga "Dastur bloklandi" deb yozadi.
  Yozuv qolsa, portni Windows xizmati yoki boshqa foydalanuvchisiz ishlaydigan dastur ushlab turibdi: o'sha kompyuterda `netstat -abno | findstr :53` buyrug'ini administrator
  nomidan bajaring. Ko'ringan dasturni (boshqa DNS dasturi, "Mobil tarmoq nuqtasi") o'chiring.
- **"O'quvchi boshqa ish stoliga o'tdi"**: o'quvchi maxsus dastur bilan o'qituvchidan yashirinmoqchi
  bo'lgan. Dastur uni qaytaradi; takrorlansa, o'sha dasturni toping va yoping.
- **"Bitta dastur oynasini yashiryapti"**: siz ko'rayotgan rasmda bu oyna yo'q. Dastur nomini kompyuter
  jurnalidan oling va ekranga o'zingiz borib qarang.
- **"Nusxalangan matn tozalanmayapti"**: imtihonda boshqa dastur buferni band qilib turibdi, uni yoping.
- **"Sayt cheklovi to'liq ishlamaydi"**: brauzerda Linor kengaytmasi yo'q, sayt bo'limlari (`youtube.com/shorts` kabi) bu brauzerda yopilmaydi. Butun saytni
  yoping yoki kengaytmasi bor Chrome va Edge'dan foydalaning.
- **"Proksi sozlamasi ochiq"**: maktab proksisi faqat Windows foydalanuvchisida yozilgan, shuning uchun Linor uni qulflamadi.
  Proksini kompyuter darajasida yozing (`HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Internet Settings`), keyin qulf
  o'zi yoqiladi. Maktabda proksi bo'lmasa, uni o'quvchi yozgan: Windows sozlamalaridan o'chiring.
- **Nashrdan keyin internet umuman yo'q, maktabda proksi bor**: 0.9.1 va undan eski versiya proksini qulflab qo'ygan bo'lishi
  mumkin. Proksini yuqoridagi joyga yozing.
- **"O'quvchi biriktirilmadi"**: kompyuter o'quvchilar ro'yxatini hali olmagan. Bir daqiqada o'zi tuzalmasa, administrator
  "O'quvchilar" bo'limida ro'yxatni nashr qilsin.
- **"Jurnal yozilmayapti"**: diskda bo'sh joy borligini tekshiring.
- **"O'quvchi administrator hisobida ishlayapti"** (sariq): Windows cheklovlari va fon rasmi administrator hisobiga qo'yilmaydi,
  o'quvchi esa Linor'ni ham o'chira oladi. Shu kompyuterda alohida administrator hisobi borligini tekshiring, keyin o'quvchi hisobini
  oddiy qiling: Sozlamalar, Hisoblar, Boshqa foydalanuvchilar, o'quvchi hisobi, "Hisob turini o'zgartirish", "Standart
  foydalanuvchi". O'quvchi Windows'ga qayta kirsa, yozuv yo'qoladi.
- **"Bitta cheklovni maktab tarmog'i boshqaradi"** (sariq): bu qiymatni maktabning guruh siyosati qo'ygan, Linor uni o'zgartirmaydi.
  Cheklov kerak bo'lsa, uni guruh siyosatida yoqing.

## Dastur o'rnatilmadi yoki o'chmadi

"Boshqaruv" → "Dasturlarni o'rnatish" → "Topshiriqlar"da har kompyuter yonida sababi yozilgan.

| Yozuv | Nima qilish kerak |
| --- | --- |
| "Xato 1603" | O'rnatuvchining umumiy xatosi. Kompyuterni qayta yoqib, takrorlang. Yana chiqsa, dasturni `Admin` hisobida qo'lda o'rnatib ko'ring: sababi oynada yoziladi |
| "Xato 1618" | Boshqa o'rnatish ketyapti, masalan Windows yangilanishi. Keyinroq takrorlang |
| "Xato 1625" | Uni maktabning guruh siyosati taqiqlagan |
| "Xato 1633" | Fayl boshqa turdagi Windows uchun (masalan, ARM). 64 bitli (x64) faylni oling |
| "Xato 1638" | Shu dasturning boshqa versiyasi bor. Avval uni o'chiring |
| "Tayyor, qayta yoqish kerak" (1641, 3010) | Bu xato emas: kompyuterni qayta yoqing |
| "o'rnatuvchi tugadi, lekin dastur paydo bo'lmadi" | O'rnatuvchi oynasiz ishlamagan yoki dastur faqat bitta foydalanuvchi uchun o'rnatilgan. Parametrini tekshiring |
| "30 daqiqada tugamadi" | O'rnatuvchi javob kutib qolgan. "Parametr yozish"da oynasiz o'rnatish parametrini to'g'rilang |
| "Kompyuterning o'zida o'chiriladi" | Linor uni oynasiz o'chira olmaydi. `Admin` hisobida: Sozlamalar, Ilovalar |
| "Tashkilot kaliti almashgan" | Topshiriqni qaytadan yuboring |

Boshqa raqam dasturning o'ziniki: uni dastur saytidan qidiring. O'rnatuvchining oxirgi yozuvlari diagnostika faylida bor
(`soft-install.log`).

- **"Avval tiklash kaliti kerak"**: [admin yo'riqnomasi](admin.md#tiklash-kaliti). Kalit yaratilgan, lekin kompyuter rad etsa, u kalitni hali
  olmagan: uni yoqib, ilovani 5 daqiqa ochiq qoldiring.
- **"Bu kompyuterda winget yo'q"**: bu Windows'da izlash vositasi yo'q (LTSC yoki eski Windows). "Fayl qo'shish" usiz ham ishlaydi.
  Vosita kerak bo'lsa, Microsoft Store'dan "App Installer"ni o'rnating.
- **"Dastur o'rnatilmasin" yonida "Qisman"**: bu nosozlik emas. Flesh-diskdagi va faqat bitta foydalanuvchi uchun o'rnatiladigan dasturlar hali
  to'silmaydi.
- **Kompyuterlar cheklovli siyosatni olmayapti**: ulardagi Linor eski. Avval uni yangilang.

## Muzlatilgan kompyuterda fayl yo'qoldi

1. Muzlatilgan kompyuterda faqat `C:\LinorData` saqlanadi. Ish stoli, "Hujjatlar" va "Yuklamalar"dagi fayllar qayta
   yuklanganda o'chadi va **tiklanmaydi**.
2. `C:\LinorData` ichini va o'qituvchi kompyuteridagi yig'ilgan ishlar papkasini (`Hujjatlar\Linor`) qarang.
3. Takrorlanmasligi uchun o'quvchilarga ish stolidagi "Linor - saqlanadigan fayllar" yorlig'ini ko'rsating va dars oxirida
   ishlarni yig'ing.
4. O'rnatilgan dastur ham yo'qolgan bo'lsa, kompyuter eritilmagan holda o'rnatilgan. Avval eriting, keyin qayta o'rnating.

## Muzlatib yoki eritib bo'lmayapti

1. O'zgarish faqat qayta yuklangandan keyin kuchga kiradi.
2. "Muzlatib bo'lmaydi" yozuvi: Windows nashri mos emas (Enterprise, Education yoki IoT Enterprise kerak) yoki o'rnatishdan
   keyin kompyuter qayta yuklanmagan.
3. **Ilovadan eritib bo'lmasa** (Boshqaruv paroli yo'qolgan, agent ishlamayapti), o'sha kompyuterning `Admin` hisobida:

   ```
   linor-student-setup.exe thaw
   ```

   Keyin kompyuterni qayta yuklang: u eriydi va o'zi qayta muzlamaydi. Faqat 0.9.1 dan keyingi versiyada bor; eskisida shu ishni
   Windows'ning `uwfmgr filter disable` buyrug'i qiladi, undan keyin ham qayta yuklanadi. Bu yo'l haqiqiy muzlatilgan
   kompyuterda hali sinalmagan: avval bittasida bajaring.

## Disk to'lib qoldi

"Diskda joy kam" yozuvi chiqsa:

1. `C:\LinorData` ichidagi eski ishlarni ko'chirib oling va o'chiring. Kompyuter muzlatilgan bo'lsa ham bu papka to'lib boradi.
2. Muzlatilmagan kompyuterda "Yuklamalar" papkasi va savatni tozalang.

"Vaqtinchalik xotira to'lib bormoqda" yozuvi chiqsa (faqat muzlatilgan kompyuterda):

1. Ishni saqlab, kompyuterni qayta yuklang: xotira bo'shaydi.
2. Tez-tez takrorlansa, "Xona siyosati" → "Texnik sozlamalar"da hajmini oshiring. U keyingi muzlatishda qo'llanadi: kompyuterni eritib,
   qayta muzlating.

## Ruxsatnoma muddati tugagan

O'qituvchi:

1. Administratordan yangi `.lnrpermit` faylini so'raydi.
2. "Sozlamalar" → "Yangi ruxsatnomani yuklash"da shu faylni yuklaydi.

Administrator: "Boshqaruv" → "O'qituvchilar"da o'qituvchi yonidagi "Uzaytirish"ni bosadi va yangi faylni beradi.

Muddat tugamagan, lekin ulanish rad etilsa: ruxsatnoma bekor qilinganmi yoki o'qituvchi kompyuterining soati noto'g'rimi,
tekshiring.

"Windows eski kalitni ochmadi" deyilsa: Windows parolini boshqa administrator majburan tiklagan yoki profil boshqa
kompyuterga ko'chirilgan. Egasi Boshqaruvni parol bilan ochsa, yangi ruxsatnoma o'zi chiqadi. O'qituvchi yozuvdagi tugma bilan
so'rov faylini saqlab, administratorga beradi. Eski kalit fayli o'chirilmaydi, papkada `.bad` nomi bilan turadi.

## Boshqaruv paroli unutilgan

Parolni tiklab bo'lmaydi va u zaxira faylini ham ochadi. Parolni eslaydigan ikkinchi odam bo'lmasa, yangi tashkilot yaratib,
hamma kompyuterlarni qayta ulash kerak: har kompyuterda `uninstall`, keyin yangi xona fayli bilan `install`.

Kompyuterlar muzlatilgan bo'lsa, `uninstall` rad etadi. Avval har birida [`thaw`](#muzlatib-yoki-eritib-bolmayapti) bajarib, qayta
yuklang.

Bunga tushib qolmaslik uchun: parolni muhrlangan konvertda direktor seyfida saqlang va kamida bitta yordamchi admin tayinlang. U
o'z paroli bilan siyosatni o'zgartiradi, kompyuterlarni eritadi va band xonani egallaydi.

## Ilova ishga tushmayapti

Linor Teacher o'rniga "Linor ishga tushmadi" oynasi chiqadi.

1. "Ma'lumotlar fayli yangiroq Linor bilan ochilgan" deyilsa, ilovaning oxirgi versiyasini o'rnating. Eski versiya bu bazani ochmaydi.
2. Aks holda kompyuterni qayta yoqing va diskda bo'sh joy borligini tekshiring.
3. Yordam bermasa, "Papkani ochish"ni bosing, oynani yoping va o'sha papkaning nomini o'zgartiring (o'chirmang), ilovani oching va "Zaxiram bor"ni
   tanlang. Eski papkani yordam so'raganda saqlab turing: jurnal va davomat faqat o'sha yerda.

## "Baza fayli buzilgan"

Disk nosozligidan keyin ilovaning bazasi qisman o'qilmay qolgan: jurnal yoki davomat yozilmayotgan bo'lishi mumkin.

1. Tashkilot egasi bo'lsangiz, "Boshqaruv" → "Zaxira"da yangi zaxira saqlashga urinib ko'ring. Saqlanmasa, oxirgisini oling.
2. Ilovani yoping va `%LOCALAPPDATA%\Linor\Teacher` papkasining nomini o'zgartiring (o'chirmang).
3. Ilovani oching va "Zaxiram bor"ni tanlang. Oddiy o'qituvchi administratordan yangi ruxsatnoma so'raydi.
4. Diskni tekshiring: `chkdsk` xato topsa, diskni almashtiring.

## Yordam so'rash

Diagnostika faylini oling va muammo qachon, qaysi kompyuterda chiqqanini yozing:

- **o'qituvchi ilovasi:** "Boshqaruv"ni parol bilan oching, keyin "Sozlamalar" → "Diagnostika faylini saqlash". Faylga yoqilgan
  o'quvchi kompyuterlarining holati va loglari ham tushadi, ularning oldiga borish shart emas;
- **ilovada ko'rinmayotgan kompyuter:** o'sha yerda `linor-student-setup.exe diag`;
- **"brauzer kengaytmasi agentni topmayapti":** o'quvchi hisobidagi `%LOCALAPPDATA%\Linor\nmh-error.txt` oxirgi sababni aytadi.

Fayl yuboriladigan manzil: Linor Teacher'da "Sozlamalar" → "Yordam" bo'limida yozilgan.

Yordamchi batafsil log so'rasa: o'sha kompyuterning loglar papkasida `log-level` nomli (kengaytmasiz) fayl yarating, ichiga `debug` deb
yozing va kompyuterni qayta yoqing. Muammo takrorlangach diagnostika faylini oling va `log-level`ni o'chiring.
