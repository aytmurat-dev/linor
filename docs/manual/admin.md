# Linor: administrator yo'riqnomasi

Bu yo'riqnoma bitta kompyuter xonasini noldan ishga tushirishga yetadi. Bo'limlarni tartib bilan bajaring:
muzlatish eng oxirida yoqiladi.

Sizga kerak bo'ladi:

- administrator (sizning) kompyuteringiz: Windows 11;
- o'quvchi kompyuterlari: **Windows 11 Enterprise, Education yoki IoT Enterprise**, 64 bitli. Home va Pro mos kelmaydi;
- hamma kompyuterlar bitta mahalliy tarmoqda, iloji bo'lsa kabel bilan;
- ikkita fayl: `linor-student-setup.exe` va Linor Teacher o'rnatuvchisi;
- ikkita flesh-disk: biri o'rnatish uchun, ikkinchisi zaxira uchun.

O'quvchi kompyuteridagi buyruqlar administrator nomidan ochilgan "Buyruqlar satri"da (cmd) bajariladi. Birinchi o'rnatishda
`linor-student-setup.exe` fleshkada turadi, keyin esa to'liq yo'li bilan yoziladi:
`"C:\Program Files\Linor\Student\linor-student-setup.exe" status`.

## 1. O'quvchi kompyuterlarini tayyorlash

Har kompyuterda:

1. Windows'ni to'liq yangilang va darsga kerakli hamma dasturlarni o'rnating.
2. Ikkita hisob bo'lsin:
   - `Admin`: administrator, kuchli parolli. Parolni o'quvchilar bilmasligi kerak;
   - `Student`: **oddiy foydalanuvchi** (administrator emas), u ham parolli.
3. `Student` hisobiga avtomatik kirishni yoqing: kompyuter yoqilganda parol so'ramasin. Buning uchun Microsoft'ning
   Autologon dasturidan foydalaning (Sysinternals to'plamida).
4. BIOS sozlamalarini parol bilan yoping, flesh-disk va diskdan yuklashni o'chiring. Aks holda o'quvchi kompyuterni boshqa
   tizimdan yuklab, himoyani chetlab o'tadi.
5. Masofaviy ish stolini (Remote Desktop) o'chiring: u orqali kirgan odamni Linor qulflay olmaydi va ko'rmaydi.
6. Sana va soatni tekshiring. Soati noto'g'ri kompyuter ulanishda muammo qiladi.

Agar o'quvchi administrator huquqiga ega bo'lsa, Linor himoyasini olib tashlay oladi va Windows cheklovlari unga umuman
ta'sir qilmaydi.

## 2. O'qituvchi ilovasini o'rnatish

1. O'z kompyuteringizda Linor Teacher o'rnatuvchisini ishga tushiring. U firewall ruxsatini ham qo'shadi.
2. Ilovani oching va "Men administratorman"ni tanlang.
3. Tashkilot nomi, ismingiz va boshqaruv parolini kiriting. Parol kamida 8 belgi. "Boshqaruv" bo'limi shu parol bilan ochiladi.
4. **Zaxira faylini** (`.lnrkey`) flesh-diskka saqlang. Uni shu kompyuterda qoldirmang.

> Zaxira fayli va parol yo'qolsa, tashkilot kalitini tiklab bo'lmaydi: hamma kompyuterlarni qaytadan ulash kerak bo'ladi.
> Ilova sozlangach, [tiklash kalitini](#tiklash-kaliti) ham yarating: u noutbukingiz o'g'irlanganda kerak bo'ladi.

5. Birinchi xona nomini kiriting, masalan `Informatika-1`.
6. Xona paketini (`.lnrroom`) o'rnatish flesh-diskiga saqlang.

## 3. Bitta kompyuterda sinash

Avval faqat **bitta** o'quvchi kompyuterini o'rnating. 3–6-bo'limlarni unda tugatib, keyin qolganlariga o'ting.

### Fayl bilan

1. Flesh-diskda `linor-student-setup.exe` va bitta `.lnrroom` fayli yonma-yon tursin. Fleshni o'quvchi hisobi ochiq
   kompyuterga ulamang: o'rnatuvchi administrator huquqida ishlaydi, yonidagi fayllarni esa almashtirib qo'yish mumkin.
2. O'quvchi kompyuterida `Admin` hisobiga kiring.
3. `linor-student-setup.exe`ni ishga tushiring va Windows so'roviga rozi bo'ling. Dastur xona faylini o'zi topadi.
4. Dastur tashkilot nomi va kodini ko'rsatadi. Kod ilovadagi "Boshqaruv" → "Xonalar" varag'idagi kod bilan bir xil bo'lsa,
   `h` deb javob bering. Boshqacha bo'lsa, xona faylini boshqa odam almashtirgan: o'rnatmang.
5. Dastur qayta yuklashni so'rasa, rozi bo'ling.

### Kod bilan

Xona faylini tashimasdan ham ulash mumkin:

1. Ilovada "Boshqaruv" → "Kompyuterlar" → "Kod bilan ulash". Xonani tanlab, "Kod yaratish"ni bosing. Oynani yopmang: kod
   10 daqiqa ishlaydi.
2. O'quvchi kompyuterida administrator nomidan ochilgan buyruq oynasida:

   ```
   linor-student-setup.exe install --pair
   ```

3. Dastur so'raganda kodni kiriting. Bitta kod bilan bir nechta kompyuterni ulash mumkin.

Linor allaqachon o'rnatilgan bo'lsa, `linor-student-setup.exe pair` yetarli.

## 4. Kompyuterni tasdiqlash

1. O'quvchi kompyuterida "Kompyuter tasdiqlanishini kutmoqda" oynasi va kod chiqadi.
2. Ilovada "Boshqaruv" → "Kompyuterlar" varag'ini oching. Kompyuter "Tasdiqlanishini kutmoqda" ro'yxatida turadi.
3. **Ikkala uzun kodni solishtiring.** Bir xil bo'lsa, nom bering (masalan `PC-01`) va "Tasdiqlash"ni bosing.
4. Kod mos kelmasa yoki kompyuterni tanimasangiz, "Rad etish"ni bosing.

Kompyuter ro'yxatda ko'rinmasa: [nosozliklar](troubleshooting.md#kompyuterlar-umuman-korinmayapti).

## 5. Birinchi siyosat

Siyosat — xonada doim ishlaydigan internet va dastur qoidalari. U nashr qilinmaguncha internet cheklanmaydi.

1. "Boshqaruv" → "Xona siyosati" varag'ida xonani tanlang.
2. Saytlar:
   - "Doim yopiq": o'qituvchi ham ocha olmaydi;
   - "Yopiq": o'qituvchi dars vaqtida ochishi mumkin;
   - "Istisno": yopiq sayt ichidagi ochiq qism.
3. "Toifalar"da kerakli ro'yxatlarni yoqing. **Kattalar saytlari ro'yxatini "Ro'yxat import qilish" bilan albatta
   qo'shing** va "Doim yopiq" qiling: ilovaning o'zida u yo'q. `bypass` (veb-proksi va VPN) va `doh` yoqiq tursin.
   "Dasturlar"da "Boshqa brauzerlar" to'plami ham yoqiq tursin: Opera'ning ichki VPN'i cheklovni chetlab o'tadi.
   Fleshkadan ishga tushirilgan notanish dastur ham qoidalarni chetlab o'tishi mumkin; Linor buni hozircha to'smaydi.
4. "Xavfsiz qidiruv" va "YouTube cheklovi"ni belgilang.
5. "Jurnal" bo'limida nima yozilishi va necha kun saqlanishini tanlang. Tanlovingizni o'quvchilar va ota-onalarga
   [yozma e'lon qiling](../privacy/notice.md).
6. Xohlasangiz, "Windows cheklovlari"ni yoqing: [13-bo'lim](#13-windows-cheklovlari). Buni kompyuterlardagi Linor
   yangilangandan keyin qiling.
7. "Nashr qilish"ni bosing. Shundan keyin o'quvchi brauzerga kengaytma o'rnata olmaydi va oldin o'rnatilganlari ham o'chadi.
   Yoniq kompyuterlar qoidalarni darhol, o'chiqlari yoqilganda oladi.

"Linor ishlamay qolsa, internet ham yopilsin" belgilangan bo'lsa, Linor nosoz kompyuterda internet ham ishlamaydi. Bu ataylab
shunday: aks holda o'quvchi dasturni ishdan chiqarib, qoidalarni chetlab o'tadi.

### Tekshirish

Sinov kompyuterida `Student` hisobida:

- [ ] bloklangan sayt ochilmaydi, oddiy sayt ochiladi;
- [ ] ilovada kompyuter "Onlayn";
- [ ] xonada "Hammasini tanlash", keyin "Qulflash" va "Qulfdan ochish" ishlaydi;
- [ ] kompyuter ekrani kartochkada ko'rinadi;
- [ ] qayta yuklangandan keyin ham hammasi shunday qoladi.

## 6. Qolgan kompyuterlar

Sinov muvaffaqiyatli bo'lsa, 3-bo'limdagi usul bilan qolganlarini o'rnating. Ko'p kompyuterni birdan tasdiqlash uchun
"Hammasini tasdiqlash"ni bosing: ular IP manzil tartibida nomlanadi. Oldin ro'yxatdagi sonni xonadagi haqiqiy kompyuterlar
soni bilan solishtiring.

### Skript bilan

```
linor-student-setup.exe install --quiet --room <fayl.lnrroom> --org <tashkilot kodi>
```

Dastur hech narsa so'ramaydi va natijani chiqish kodi bilan bildiradi:

- `0`: tayyor;
- `3010`: tayyor, lekin Windows'ni qayta yuklash kerak. Ungacha qulf tugmalarni to'smaydi va muzlatib bo'lmaydi;
- `6`: kompyuter muzlatilgan. Avval "doimiy" eriting;
- `9`: boshqa o'rnatish hali tugamagan;
- `11`: xona fayli boshqa tashkilotniki.

Qolgan kodlar: `linor-student-setup.exe help`. O'chirishni ham skriptda shu fayl bilan bajaring:
`linor-student-setup.exe uninstall`. `Program Files` ichidagi nusxa ishini alohida oynada davom ettiradi, shuning uchun uning
chiqish kodi natijani bildirmaydi.

### Disk obrazi bilan

Kompyuterlar bir xil bo'lsa, bittasini tayyorlab, diskini ko'chirish tezroq:

1. Namuna kompyuterda dasturlarni va Linor'ni o'rnating, `.lnrroom` faylini bering. Muzlatmang.
2. Administrator nomidan `linor-student-setup.exe prepare-image` ni bajaring.
3. Kompyuterni **o'chiring** (qayta yuklamang) va disk obrazini oling. Yoqib yuborsangiz, 2-qadamni takrorlang.
4. Obrazdan tiklangan har kompyuter yangi kod bilan "Tasdiqlanishini kutmoqda" ro'yxatida chiqadi.

Ona platasi almashtirilgan kompyuter ham yangi kompyuter hisoblanadi va qayta tasdiqlanadi.

## 7. O'qituvchilarni qo'shish

Har o'qituvchi o'z kompyuteridan ishlaydi.

1. O'qituvchi Linor Teacher'ni o'rnatadi, "Men o'qituvchiman"ni tanlaydi va so'rov faylini (`.lnrteacher`) sizga beradi.
2. Siz "Boshqaruv" → "O'qituvchilar" → "O'qituvchi qo'shish"da shu faylni tanlaysiz. Ekrandagi kodni o'qituvchi bilan **og'zaki**
   solishtiring.
3. Rol, xonalar va muddatni belgilab, ruxsatnomani (`.lnrpermit`) saqlang va o'qituvchiga bering.

Kamida bitta yordamchi admin tayinlang: parol unutilsa yoki noutbukingiz buzilsa, xonalarni u boshqarib turadi va muzlatilgan
kompyuterlarni erita oladi.

Rollar:

- "O'qituvchi": faqat dars o'tkazadi;
- "O'qituvchi va yordamchi admin": siyosat, muzlatish va yangilashni ham boshqaradi, band xonani majburiy egallay oladi.

0.9.1 yoki undan eski versiyada yordamchi admin bo'lgan o'qituvchi yangilanishdan keyin yangi so'rov fayli yuborsin: eski
ruxsatnoma endi administrator huquqini bermaydi.

Shu o'qituvchining amaldagi ruxsatnomasi bo'lsa (masalan rolini yoki xonalarini kamaytirsangiz), yangi fayl saqlanishi bilan
eskisi bekor qilinadi. O'qituvchi yangi faylni "Sozlamalar" → "Yangi ruxsatnomani yuklash"da yuklaydi.

O'qituvchi ketsa yoki kompyuteri yo'qolsa, shu varaqda "Ruxsatnomani bekor qilish"ni bosing. Bekor qilish kompyuterlarga siz yoki
boshqa o'qituvchi ular bilan bog'langanda yetib boradi.

### Kalitni almashtirish

Kimdir ochiq qolgan kompyuterda ishlagan bo'lsa va ilova kalitidan nusxa olgan bo'lishi mumkin bo'lsa:

1. Linor Teacher'ni yoping.
2. `%LOCALAPPDATA%\Linor\Teacher` papkasidagi `teacher_key.bin` faylini o'chiring va ilovani oching.
3. Egasi Boshqaruvni parol bilan ochadi: yangi kalitga yangi ruxsatnoma chiqadi, eskisi bekor bo'ladi. O'qituvchi sariq
   yozuvdagi tugma bilan yangi so'rov faylini saqlab, sizga beradi; siz eski ruxsatnomasini bekor qilib, yangisini berasiz.

## 8. O'quvchilar ro'yxati (ixtiyoriy)

Hisobot va so'rovnomalarda o'quvchi ismi chiqishi uchun:

1. "Boshqaruv" → "O'quvchilar" → "CSV fayldan yuklash". Har qatorda sinf va ism: `5-A;Aliyev Vali`.
   Avval nima qo'shilishi ko'rsatiladi: yangilar, takrorlar va xato qatorlarning raqami. "Qo'shish"ni bosguningizcha hech narsa
   yozilmaydi.
2. PIN bilan kirish kerak bo'lsa, o'quvchilarni belgilab "PIN yaratish"ni bosing va ro'yxatni **darhol** chop eting: u bir marta
   ko'rsatiladi. Ro'yxat siz "Ha, yozib oldim"ni bosmaguningizcha yopilmaydi.
3. "Xonalar" → "Sinflar"da har xonada o'qiydigan sinflarni belgilang: kompyuterlarda faqat shu bolalarning ismi va PIN xeshi
   turadi. Hech biri belgilanmagan xonaga butun maktab ro'yxati boradi.
4. "Ro'yxatni nashr qilish"ni bosing.
5. "Xona siyosati" → "O'quvchi kirishi"da usulni tanlab, qoidalarni nashr qiling.

Dars paytida kirish oynasida faqat shu darsning sinfi chiqadi. Darsdan tashqarida o'quvchi avval sinfini, keyin ismini tanlaydi.

Haqiqiy o'quvchilar kiritilgan har o'qituvchi noutbukida BitLocker yoqilgan bo'lishi **shart**: ro'yxat, davomat va jurnal
diskda shifrlanmagan holda turadi.

### Yangi o'quv yili

Sinflarni yuqorisidan boshlab ko'chiring, aks holda "faol o'quvchilar bor" xatosi chiqadi:

1. Bitiruvchi sinfni tanlang, hammasini belgilab "Faolsiz qilish"ni bosing. Ularning PIN'lari darhol o'chadi.
2. 10-A ni tanlab "Sinfni ko'chirish" → `11-A`, keyin 9-A → `10-A` va hokazo. PIN va o'rin saqlanadi.
3. Yangi kelganlarni CSV fayldan yuklang. Oldin faolsiz qilingan bola qaytgan bo'lsa, oyna uni faollashtirishni taklif qiladi.
4. "Xonalar" → "Sinflar"dagi belgilarni yangilang: belgilanmagan yangi sinf o'quvchilari o'sha xonada kira olmaydi.
5. Ro'yxatni nashr qiling.

### O'quvchi ma'lumotini o'chirish

Ota-ona so'rasa: o'quvchini faolsiz qiling, "O'chirish"ni bosing va ro'yxatni nashr qiling. Ismi, PIN'i, o'rni, davomati, test
natijalari va jurnaldagi izi shu ilovadan o'chadi. Bundan tashqari:

- eski zaxira va Excel fayllarini o'zingiz o'chiring;
- boshqa o'qituvchilarning ilovasida ism ro'yxatdan chiqadi, lekin ular o'tgan darslar davomati 400 kungacha qoladi;
- o'quvchi kompyuterlarining jurnalida yozuvlar "Jurnal" bo'limida tanlangan kun o'tgach o'chadi.

Test natijalari va amallar tarixi 400 kundan keyin o'zi o'chadi. Davomat endi yuritilmaydi: eski versiyada yozilgani ham shu
muddatda o'chadi.

## 9. Muzlatish

Muzlatilgan kompyuterda C: diskdagi har qanday o'zgarish qayta yuklanganda yo'qoladi. Faqat `C:\LinorData` papkasi saqlanadi;
o'quvchining ish stolida unga yorliq bor.

> **0.9 versiyalarida muzlatish o'chiq.** U haqiqiy kompyuterda sinab bo'lingach yoqiladi. Quyidagi tartib o'shanda kerak
> bo'ladi; ilgari muzlatilgan kompyuterni eritish hozir ham ishlaydi.

> Muzlatishni avval bitta kompyuterda yoqing va bir necha kun kuzating.

1. "Boshqaruv" → "Muzlatish"da "Birinchi muzlatishdan oldin" ro'yxatidagi har bandni haqiqatan bajarib, belgilang.
2. Kompyuterlarni bosib tanlang va "Muzlatish"ni bosing. "Har birining tafsiloti" disk va xotira holatini ko'rsatadi.
3. "30 soniyadan keyin qayta yuklansin"ni belgilang (buning uchun shu xonaga kirgan bo'lishingiz kerak) yoki kompyuterni keyin o'zingiz qayta yuklang.
4. Tekshiring: ish stoliga fayl qo'ying, qayta yuklang. Fayl yo'qolishi, `C:\LinorData` ichidagisi qolishi kerak.

Dastur o'rnatish yoki sozlamani o'zgartirish uchun "Eritish"ni tanlang, necha marta yuklanguncha erigan turishini belgilang.
Tugagach kompyuter o'zi yana muzlaydi.

Windows yangilanishlari uchun "Xona siyosati" → "Texnik sozlamalar"da xizmat oynasini yoqing: haftaning bir soatida kompyuterlar
yangilanadi. O'sha vaqtda ular yoqilgan bo'lishi kerak. Brauzer va boshqa dasturlarni oyiga bir marta "doimiy" eritib yangilang,
keyin qayta muzlating.

## 10. Linor'ni yangilash

> **0.9 versiyalarida `.lnrpkg` paketi ishlamaydi:** reliz kaliti hali yaratilmagan, kompyuterlar har paketni rad etadi.
> Hozir yangilash uchun yangi `linor-student-setup.exe`ni har kompyuterda ishga tushiring. Quyidagi tartib reliz kaliti bor
> versiyadan boshlab ishlaydi.

1. "Boshqaruv" → "Yangilash" → "Paketni tanlash": yangi `.lnrpkg` faylini tanlang.
2. "Avval bitta kompyuterda sinash" bilan bitta kompyuterga yuboring.
3. U yangi versiyada 11 daqiqa onlayn tursa, "Hammasiga" tugmasi yoqiladi.

Paket nosoz bo'lsa, kompyuter o'zi eski versiyaga qaytadi va ilova buni ko'rsatadi. Paket rad etilsa, o'sha versiyaning
`linor-student-setup.exe` faylini har kompyuterda ishga tushiring: sozlamalar va xona saqlanib qoladi. Muzlatilgan kompyuterni
avval "doimiy" eriting.
Bitta kompyuter orqaga qaytsa, tarqatish hamma uchun to'xtaydi. Boshqa kompyuterda yangi versiya yaxshi ishlayotgan
bo'lsa, "Shu ... tasisiz davom etish"ni bosing: o'sha kompyuter chetda qoladi.

### O'qituvchi ilovasi

Ilova o'zi yangilanmaydi. Avval hamma o'qituvchi noutbukini, keyin o'quvchi kompyuterlarini yangilang.

1. "Boshqaruv" → "Zaxira" → "Zaxira faylini saqlash".
2. Ilovani yoping va yangi o'rnatuvchini ishga tushiring. Ma'lumotlar saqlanib qoladi.
3. Birinchi ochilishda baza yangilansa, eski holati `%LOCALAPPDATA%\Linor\Teacher\teacher.old.sqlite` faylida qoladi.

Eski versiyaga qaytish: ilovani yoping, o'sha papkadagi `teacher.sqlite`, `teacher.sqlite-wal` va `teacher.sqlite-shm`
fayllarini boshqa joyga ko'chiring, `teacher.old.sqlite` nomini `teacher.sqlite`ga o'zgartiring va eski o'rnatuvchini ishga
tushiring. Yangi versiyada kiritilgan davomat va jurnal eski bazada bo'lmaydi.

## 11. Zaxira

Ilova zaxira eskirganini yoki oxirgi zaxiradan 30 kun o'tganini aytsa, "Boshqaruv" → "Zaxira" → "Zaxira faylini saqlash"ni
bosing. Fayl kompyuterdan tashqarida tursin. Unda tashkilot kaliti, xonalar, kompyuterlar, ruxsatnomalar, siyosatlar, andozalar,
o'quvchilar ro'yxati va davomat bor, hammasi parol bilan shifrlangan. Jurnal, so'rovnoma natijalari va fayldan yuklangan sayt
ro'yxatlari zaxiraga kirmaydi. O'sha ro'yxatlarning fayllarini saqlab qo'ying: tiklashdan keyin "Xona siyosati"da "Bu ro'yxat
ushbu dasturda yo'q" deb turgan toifani qayta yuklab, siyosatni nashr qilasiz.

Parolni almashtirsangiz ("Boshqaruv" → "Parolni almashtirish"), eski zaxiralar eski parol bilan ochiladi. Yangisini saqlab,
eskilarini o'chiring.

Kompyuteringiz almashganda:

1. Yangi kompyuterda Linor Teacher'ni o'rnating va "Zaxiram bor"ni tanlang.
2. Zaxira fayli va boshqaruv parolini kiriting.
3. Eski kompyuter yo'qolgan yoki o'g'irlangan bo'lsa, "Eski kompyuter yo'qolganmi?" savoliga "Ha, yo'qolgan" deb javob bering: uning ruxsatnomasi bekor qilinadi.
   Parolni boshqa birov bilishi mumkin bo'lsa, tashkilot kalitini ham almashtiring (pastda).

### Tiklash kaliti

Noutbukingiz yoki zaxira fayli parol bilan birga begona qo'lga o'tsa, tashkilot kalitini almashtirish kerak bo'ladi. Buni
faqat oldindan yaratilgan tiklash kaliti bilan qilish mumkin, shuning uchun uni **birinchi kuniyoq** yarating:

1. "Boshqaruv" → "Zaxira" → "Tiklash kalitini yaratish".
2. Boshqaruv parolidan boshqa parol o'ylab toping va faylni (`.lnrrecovery`) flesh-diskka saqlang.
3. Faylni ikkinchi flesh-diskka ham ko'chiring. Ikkalasi noutbuk va `.lnrkey` faylidan alohida, qulflanadigan joyda tursin,
   paroli esa boshqa joyda qog'ozda.
4. Har xona kompyuterlarini bir marta yoqib, ilovani 5 daqiqa ochiq qoldiring, boshqa o'qituvchilar ham o'z ilovasini xonada
   bir marta ochsin: ular kalitni shunda bilib oladi. Kompyuterlar avval 0.9.1 dan keyingi versiyaga yangilangan bo'lsin.

Tiklash kaliti bitta bo'ladi: fayl yoki paroli yo'qolsa, o'rniga boshqasini yaratib bo'lmaydi. Avval saqlangan xona paketlarini
(`.lnrroom`) qayta saqlang.

### Tashkilot kalitini almashtirish

1. Noutbuk yo'qolgan bo'lsa, avval ilovani boshqa kompyuterda zaxiradan tiklang. Dars ketayotgan bo'lmasin.
2. "Boshqaruv" → "Zaxira" → "Tashkilot kalitini almashtirish". Tiklash kalitining paroli va Boshqaruv uchun **yangi** parolni
   kiriting, keyin `.lnrrecovery` faylini tanlang.
3. Kompyuterlarni xonada yoqing va ilovani ochiq qoldiring. Ular yangi kalitni o'zi oladi va Linor ularda qayta ishga tushadi.
   "Zaxira" varag'ida yangi kalitni hali olmagan kompyuterlar yozib turiladi. Ro'yxat bo'shamaguncha o'sha kompyuterlar eski
   kalitga ham bo'ysunadi. Topilmagan kompyuterda `uninstall`, keyin yangi xona fayli bilan `install` bajaring.
4. Yangi zaxira saqlang, eski `.lnrkey` fayllarini o'chiring, xona paketlarini qayta saqlang.
5. Har bir o'qituvchiga yangi fayl bering: "O'qituvchilar" → "Uzaytirish". U faylni o'z ilovasida ochmaguncha kompyuterlarga
   ulana olmaydi. Yordamchi adminni qayta tayinlang. Ilova faylni "boshqa tashkilotniki" desa, u kompyuterlar tiklash kalitini
   olganidan beri xonada ochilmagan: unda Linor Teacher'ni noldan sozlab, odatdagidek yangi ruxsatnoma bering.
6. Yordamchi admin nashr qilgan siyosat o'tmaydi, faqat o'zingiz nashr qilgani o'tadi. Har xonaning "Xona siyosati"ni tekshirib, qayta nashr qiling.

## 12. Dasturlarni o'rnatish, yangilash va o'chirish

> Bu bo'lim avtomatik testlardan o'tgan, lekin haqiqiy sinfda hali sinalmagan. Avval bitta kompyuterda ko'ring.

Oldindan bir marta kerak: [tiklash kaliti](#tiklash-kaliti) yaratilgan va kompyuterlar uni olgan bo'lsin. O'rnatishda shu
kalit fayli ham, Windows paroli ham so'ralmaydi: Boshqaruv paroli bilan bo'limga kirish yetarli. Kompyuterlar muzlatilmagan
bo'lsin, aks holda dastur qayta yoqilganda yo'qoladi.

1. "Boshqaruv" → "Dasturlarni o'rnatish". Dasturni qo'shing:
   - "Internetdan izlash": nomini inglizcha yozing. Bunga ilova turgan kompyuterda Windows'ning winget vositasi kerak;
   - "Fayl qo'shish": saytdan yuklangan `.msi` yoki `.exe` fayl. Yonida "Imzosiz" chiqsa, u rasmiy saytdan ekaniga ishonch hosil qiling.
2. "Sinash": dastur bitta kompyuterga o'rnatiladi. O'sha kompyuterda uni ochib ko'ring.
3. "O'rnatish": kompyuterlarni tanlang. O'chiq kompyuter yonganda oladi (7 kun kutadi), dars ketayotganida esa dars tugagach
   o'rnatiladi. O'quvchi kompyuterlariga internet kerak emas.
4. Natija "Topshiriqlar"da. "Xatolarini takrorlash" faqat xato bo'lganlariga qayta yuboradi.

**Yangilash.** "Yangilanishlarni tekshirish"ni bosing. Yangisi chiqqan dasturda "Yangilash" tugmasi paydo bo'ladi. Fayldan
qo'shilgan dasturni avval "Internetdan topish" bilan bog'lang yoki yangi faylini qo'shing.

**O'chirish.** "Kompyuterlarda bor" varag'ida dasturni toping va "O'chirish"ni bosing. Dastur ochiq bo'lsa, yopiladi.

**Oynasiz o'rnatilmaydigan dasturlar.** Linor `.msi`, NSIS, Inno Setup va Burn fayllarini o'zi biladi. Boshqasida "Parametr
yozilmagan" deb turadi: dastur saytida "silent install" deb qidiring va topilgan parametrni yozing (masalan, `/S`). Bunday parametri
yo'q dasturni kompyuterning o'zida, `Admin` hisobida o'rnating. Parametr noto'g'ri bo'lsa, o'rnatuvchi 30 daqiqadan keyin
to'xtatiladi.

### O'quvchi dastur so'rasa

"Windows cheklovlari"da "Dastur o'rnatilmasin" yoqiq bo'lsa, o'quvchi soat yonidagi Linor belgisidan "Dastur o'rnatish"ni
ochib, o'rnatuvchi faylni yuboradi. Boshqaruv tugmasida son chiqadi, so'rov "Dasturlarni o'rnatish" sahifasi tepasida turadi
va 30 daqiqa kutadi:

- "Ruxsat berish": dastur darhol, dars paytida ham o'rnatiladi (imtihonda emas);
- "Kod olish": o'quvchiga 8 belgili kodni ayting. U faqat shu kompyuter va shu fayl uchun, 10 daqiqa va bir marta ishlaydi;
- "Rad etish": sababini yozsangiz, o'quvchi uni ko'radi.

Boshqaruv yoki Windows administrator parolini o'quvchi kompyuterida yozmang: bu usulda u kerak emas.

## 13. Windows cheklovlari

"Xona siyosati" → "Windows cheklovlari". Beshta kalit bor: fon rasmi, Sozlamalar sahifalari, Windows paroli, Microsoft Store,
dastur o'rnatish. "Tavsiya etilganini yoqish" hammasini yoqadi, keyin siyosatni nashr qiling.

- **Avval hamma kompyuterda Linor yangilangan bo'lsin.** Eski versiya cheklovli siyosatni qabul qilmaydi va oldingisi bilan
  ishlayveradi.
- Cheklovlar administrator hisobiga qo'yilmaydi. Qizil raqam o'quvchisi administrator bo'lgan kompyuterlarni ko'rsatadi.
- Ba'zilari o'quvchi Windows'ga qayta kirgach ishlaydi.
- "Qisman" degani: administrator paroli so'raladigan oyna chiqmaydi, lekin o'quvchi faqat o'zi uchun o'rnatiladigan va flesh-diskdagi
  dasturlarni ocha oladi.
- "Dastur o'rnatilmasin" yoqilgach, o'quvchi hisobida turib "Administrator nomidan ishga tushirish" ham ishlamaydi. Kompyuterda
  sozlama kerak bo'lsa, `Admin` hisobiga kiring.

### Qulf ekrani

"Xona siyosati" → "Qulf ekrani"da o'qituvchi ekranlarni qulflaganda nima ko'rinishini tanlaysiz: katta qulf ostida rang yoki
rasm turadi. "Shaffoflik" oshirilsa, o'quvchining ish stoli rang ostidan ko'rinadi. Rasm hujjatga sig'ishi uchun kichraytiriladi.
O'zgarish siyosat nashr qilingandan keyin ishlaydi. Eski versiyadagi kompyuterlar avvalgi sariq ekranni ko'rsataveradi.

## 14. Kompyuterni chiqarish yoki ko'chirish

- **Boshqa xonaga:** o'sha kompyuterda `linor-student-setup.exe pair` ni yangi xona kodi bilan bajaring va yangi xonada tasdiqlang.
- **Butunlay chiqarish:** kompyuterni eriting, tarmoqqa ulang va "Kompyuterlar" sahifasida uning qatoridagi savat belgisini bosib, "Olib tashlash"ni tanlang.
  Kompyuter xonani unutadi, internet qoidalari olib tashlanadi. U o'chiq bo'lsa, keyin tarmoqda ko'ringanda va Boshqaruv ochiq
  bo'lganda ilova uni o'zi chiqaradi.
- **Dasturni o'chirish:** administrator nomidan `linor-student-setup.exe uninstall`.

## 15. Internet orqali dars (ixtiyoriy)

O'qituvchi maktabdan tashqarida bo'lsa, unga Linor Relay serveri kerak. Uni o'rnatish texnik mutaxassis ishi:
`deploy/relay/README.md`. Keyin "Boshqaruv" → "Internet orqali"da manzilni saqlang va xonalarni yoqing. Bu
o'zgarish kompyuterlarga faqat mahalliy tarmoqda yetib boradi.

## Muammo chiqsa

[Nosozliklar yo'riqnomasi](troubleshooting.md)ga qarang. Yordam so'raganda diagnostika faylini qo'shing:

- o'qituvchi ilovasida: Boshqaruvni oching, keyin "Sozlamalar" → "Diagnostika faylini saqlash". Yoqilgan o'quvchi
  kompyuterlarining loglari ham qo'shiladi;
- ilovada ko'rinmayotgan o'quvchi kompyuterida: administrator nomidan `linor-student-setup.exe diag`.

Faylda kalitlar, parollar va jurnal bazasi yo'q. Kompyuter nomlari va tarmoq manzillari bor.
