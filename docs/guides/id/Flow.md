# Flow

## Apa halaman ini

Di sinilah agen AI bekerja: Claude Code, OpenCode, Gemini CLI, Codex, atau perintah apa pun buatan Anda. Setiap **kanal** adalah agen di terminal sungguhan, yang berjalan di satu folder proyek. Di sebelah kiri ada kartu “Kanal”, di tengah terminal kanal yang dipilih dengan nama dan foldernya di atas. Di sebelah kanan ada metrik agen (“Token”, “Minggu”, “Kontrol”) dan di bawahnya folder “Proyek” Anda dengan guliran sendiri.

## Yang dapat Anda lakukan di sini

- berbicara dengan agen di jendela obrolan bergaya aplikasi, atau beralih ke terminalnya (<kbd>Obrolan</kbd> / <kbd>Terminal</kbd> di atas agen);
- memulai agen di folder proyek dengan ▶ dan menghentikannya dengan ■;
- menjalankan beberapa kanal sekaligus dan berpindah dengan <kbd>Ctrl+1</kbd>…<kbd>Ctrl+9</kbd>;
- menutup kanal dengan tanda silangnya, klik tengah, atau menu klik kanan; mengganti nama kanal;
- membuka terminal biasa (ikon terminal di kartu “Kanal”, atau klik tengah area kosong di daftar kanal);
- melihat di sebelah kanan berapa token yang dipakai agen hari ini, dalam 7 atau 30 hari, berapa banyak inputnya berasal dari cache (cincin), dan bagaimana pekerjaan berjalan dari hari ke hari;
- melihat di mana agen menulis sesuatu saat Anda berada di tempat lain (titik biru) dan di mana agen **menunggu Anda** (titik kuning + notifikasi);
- melihat status git setiap proyek: file yang belum di-commit dan, terpisah untuk setiap server (GitHub, Forgejo…), apakah semuanya sudah di-push;
- membuat folder dan catatan `.md` di folder proyek, mengganti namanya, atau memindahkannya ke sampah;
- memulai sesi baru dengan agen, melanjutkan sesi mana pun sebelumnya, atau meringkas percakapan yang panjang — di menu kanal ⋯;
- menempelkan tangkapan layar, video, atau file apa pun ke percakapan — <kbd>Ctrl+V</kbd> atau seret ke jendela agen;
- memindahkan percakapan dari satu agen ke agen lain, termasuk dari ChatGPT, Claude.ai, atau Gemini;
- membuka file `.md` (rencana, `README.md`, `PLAN.md`) di editor langsung di sini.

## Cara mulai bekerja pada proyek

1. Di sebelah kanan, tekan <kbd>Pilih folder proyek</kbd> dan pilih folder berisi proyek Anda (sekali saja; ubah di Pengaturan → Flow).
2. Tekan ▶ <kbd>Mulai</kbd> di samping proyek. Kanal dengan nama folder itu muncul dan agen mulai berjalan di dalamnya.
3. Bicaralah dengan agen di terminal seperti biasa. Jika Anda sudah pernah berbicara dengan Claude di folder ini, percakapan akan berlanjut.
4. Untuk menghentikan agen, tekan ■ <kbd>Hentikan</kbd> di samping proyek atau di bagian atas kanal. Semua yang dijalankan agen (server pengembangan, perintah latar belakang) ikut berhenti — di Linux maupun di Windows. Layar tetap ada sampai Anda memulai kanal lagi.

## Cara menutup kanal

1. Arahkan kursor ke kanal di daftar sebelah kiri — tanda silang muncul menggantikan nomornya.
2. Klik tanda silang. Atau klik tengah kanal, atau klik kanan → <kbd>Tutup</kbd>.
3. Jika ada yang berjalan di kanal, aplikasi bertanya dulu — tekan <kbd>Hentikan dan tutup</kbd>. Agen atau terminal berhenti dan kanal hilang dari daftar.

Percakapan agen tidak hilang: ▶ di samping proyek di sebelah kanan membuka kanal baru dan Claude melanjutkan percakapan yang sama.

Klik kanan pada kanal juga memungkinkan Anda <kbd>Ganti nama</kbd>, <kbd>Hentikan</kbd>, atau <kbd>Mulai</kbd>, dan membuka <kbd>Pengaturan kanal</kbd>.

![Menu kanal](../../img/flow-channel-menu.png)

## Cara membuka terminal biasa

1. Di kartu “Kanal”, tekan ikon terminal di samping <kbd>+</kbd>. Atau klik tengah area kosong di daftar kanal.
2. “Terminal 1” (lalu 2, 3…) muncul di daftar, sudah terbuka di folder beranda Anda.
3. Ini adalah shell biasa Anda dengan pengaturan Anda: zsh membaca `~/.zshrc`, bash membaca filenya sendiri, sama seperti terminal sistem.
4. Ganti namanya dengan klik kanan → <kbd>Ganti nama</kbd>. Tutup seperti kanal lainnya (tanda silang, klik tengah, menu).

Terminal berjalan di tmux seperti agen: menutup aplikasi tidak menghentikannya. Waktu di terminal tidak dihitung sebagai kerja agen.

![Terminal di Flow](../../img/flow-terminal.png)

## Cara membuat kanal sendiri

1. Di kartu “Kanal”, tekan <kbd>+</kbd> (<kbd>Kanal baru</kbd>).
2. Masukkan nama, tekan <kbd>Pilih folder</kbd>, dan pilih agen.
3. Untuk <kbd>Perintah kustom</kbd>, ketik perintah (misalnya `npm run dev`) atau biarkan kosong untuk terminal biasa.
4. Tekan <kbd>Simpan</kbd>, lalu <kbd>Mulai</kbd>.

Ubah kanal dengan ⚙ di bagian atasnya atau dengan mengklik dua kali di daftar. Seret kanal untuk mengubah urutannya: garis biru menunjukkan tempat kanal akan diletakkan.

## Cara bekerja dengan file proyek

1. Klik folder di sebelah kanan untuk membentangkannya.
2. Klik kanan atau <kbd>⋯</kbd>: <kbd>Folder baru</kbd>, <kbd>Catatan .md baru</kbd>, <kbd>Ganti nama</kbd>, <kbd>Pindahkan ke sampah</kbd>.
3. Klik file `.md` untuk membukanya di tengah; file tersimpan sendiri. Kembali dengan <kbd>Kembali ke terminal</kbd>.

## Cara melihat apa yang sudah di-push

Tanda git ada di bawah nama kanal dan di judul terminal. Arahkan kursor untuk melihat detailnya.

- <kbd>✎3</kbd> — 3 file diubah atau ditambahkan dan belum di-commit;
- <kbd>origin ✓</kbd> — server `origin` sudah memiliki semuanya;
- <kbd>forgejo ↑2</kbd> — 2 commit belum di-push ke `forgejo`; “tag” — sebuah tag (misalnya versi baru) belum di-push;
- <kbd>origin ↓</kbd> — server memiliki commit yang lebih baru daripada Anda;
- <kbd>forgejo ⚠</kbd> (putus-putus) — server tidak merespons dalam 10 detik (mati atau tidak ada jaringan).

Proyek di sebelah kanan hanya memiliki satu tanda: yang paling penting di antaranya. Server diperiksa setiap 5 menit, saat Anda kembali ke jendela, setelah agen keluar, dan dengan tombol ↻ di samping tanda. Aplikasi hanya membaca status server dan tidak pernah mengubah repositori Anda.

## Cara berbicara dengan agen di obrolan

Kanal Claude Code, Codex, Gemini CLI, dan OpenCode terbuka sebagai obrolan: pesan Anda di sebelah kanan, jawaban agen sebagai teks, dan apa yang dilakukannya (membaca, mengubah, menjalankan) sebagai baris pendek. Klik sebuah baris untuk melihat perubahan di file atau keluaran perintah.

1. Tulis pesan di bawah dan tekan <kbd>Enter</kbd> (<kbd>Shift+Enter</kbd> untuk baris baru).
2. File: ikon klip kertas, <kbd>Ctrl+V</kbd>, atau seret ke obrolan.
3. Selama agen bekerja, apa yang sedang dilakukannya tampil di atas kotak input; <kbd>Hentikan jawaban</kbd> menghentikannya.
4. Saat agen meminta izin atau menawarkan pilihan, muncul kartu <kbd>Agen menunggu Anda</kbd> dengan layarnya dan tombol tuts (1, 2, 3, panah, <kbd>Enter</kbd>, <kbd>Esc</kbd>). Untuk hal lain, pilih <kbd>Buka terminal</kbd>.
5. Sakelar <kbd>Obrolan</kbd> / <kbd>Terminal</kbd> di atas agen menampilkan agen yang sama dan percakapan yang sama; aplikasi mengingat pilihan untuk setiap kanal.

![Obrolan dengan agen](../../img/flow-chat.png)

Agen bekerja persis seperti di terminal, dengan login Anda dan pengaturannya sendiri: obrolan membaca catatan percakapan milik agen sendiri dan mengetikkan pesan Anda ke terminalnya.

![Agen menunggu Anda](../../img/flow-chat-waiting.png)

## Saat agen menunggu Anda

Jika agen selesai atau meminta izin saat Anda berada di kanal, halaman, atau jendela lain, titik kanal berubah kuning, suara diputar, notifikasi sistem muncul, dan aplikasi berkedip di bilah tugas. Tanda hilang begitu Anda membuka kanal.

- Nonaktifkan notifikasi di Pengaturan → Flow; pilih suara di Pengaturan → Notifikasi (<kbd>Senyap</kbd> untuk mematikannya).
- Aplikasi menganggap agen menunggu jika agen membunyikan bel terminal, atau sempat bekerja lalu diam selama 10 detik.

Jumlah agen yang menunggu Anda juga terlihat dari halaman lain: angka kuning di samping <kbd>Flow</kbd> di menu kiri. Titik merah di sana berarti agen keluar dengan kesalahan dan Anda belum membuka kanalnya.

Agen berjalan di tmux (jika terinstal): tutup jendela atau kunci profil dan agen tetap bekerja; saat Anda membuka aplikasi lagi, kanal tersambung ke sesi yang sama. Memuat ulang jendela (<kbd>F5</kbd>) juga tidak mengganggu agen.

Setelah komputer dimatikan (atau listrik padam), atau tanpa tmux setelah aplikasi ditutup, kanal yang sedang berjalan akan dimulai lagi dengan sendirinya begitu Anda masuk, dan melanjutkan percakapannya. Kanal yang Anda hentikan dengan <kbd>Hentikan</kbd>, atau yang agennya keluar sendiri (misalnya `/exit`), tidak dipulihkan. Nonaktifkan di “Pengaturan → Flow → Pulihkan agen setelah dimulai ulang”.

## Cara bekerja dengan agen di komputer lain

Flow di ponsel atau PC lain menampilkan kanal komputer Anda: agen dan percakapan yang sama, bukan salinan. Agennya sendiri berjalan di komputer itu.

1. Di PC tempat agen berada: Pengaturan → **Akses ke Flow** → nyalakan akses → <kbd>Hubungkan perangkat</kbd>.
2. Di ponsel atau PC lain: <kbd>Flow</kbd> → <kbd>Tambah komputer</kbd>. Dengan ponsel, pindai kodenya; di PC, masukkan alamat dan kode.
3. Bandingkan empat kata di kedua layar. Jika sama, pilih tingkat akses di PC dan tekan <kbd>Kata-katanya cocok, izinkan</kbd>. Jika berbeda, batalkan.
4. Di ponsel, konfirmasi bahwa ini Anda dengan sidik jari atau kunci layar. Ponsel bertanya lagi setelah 15 menit tanpa aktivitas dan sedikitnya sekali tiap 8 jam.
5. Pilih kanal. Di ponsel, yang menunggu Anda berada paling depan; <kbd>Ya</kbd>, <kbd>Tidak</kbd>, <kbd>Esc</kbd>, dan <kbd>Ctrl+C</kbd> ada di atas kolom, terminal dan file di bagian atas. Di PC, kanal komputer lain ada di bawah kanal Anda, dan bingkai warna plum mengingatkan ke mana tulisan Anda pergi.

![Kanal komputer lain di PC](../../img/flow-remote.png)

![Flow di ponsel](../../img/phone-flow.png)

Perlu diketahui:

- Kedua perangkat harus berada di jaringan yang sama atau di VPN Anda. Tidak ada akses lewat internet tanpa VPN.
- Setelah PC itu dinyalakan ulang, seseorang harus membuka profil di sana.
- Selama agen bertanya, kolom pesan dikunci agar pesan tidak menjadi jawaban yang tidak disengaja.
- Jika agen mengizinkan beberapa pilihan, nomornya hanya mencentang. Setelah semuanya dicentang, tekan <kbd>Kirim pilihan</kbd>.
- File yang Anda lampirkan dikirim ke komputer itu.
- Notifikasi bahwa agen menunggu hanya datang selama aplikasi terbuka.
- Dengan tingkat “Hanya melihat” Anda bisa melihat, tetapi tidak menulis.

## Cara memilih apakah Claude Code meminta izin

Biasanya Claude Code bertanya di terminal sebelum menjalankan perintah atau mengubah file (kapan tepatnya ditentukan oleh pengaturannya sendiri). Di profil baru, aplikasi membiarkannya begitu. Agar ia bekerja tanpa bertanya:

1. Buka <kbd>Pengaturan</kbd> → <kbd>Agen</kbd> dan aktifkan <kbd>Izinkan Claude Code bekerja tanpa meminta izin</kbd> di kartu Claude Code.
2. Hentikan kanal lalu mulai lagi.

**Hati-hati:** Claude Code kemudian dijalankan dengan `--dangerously-skip-permissions`. Ia menjalankan perintah apa pun serta mengubah atau menghapus file apa pun yang dapat diakses akun Anda, tanpa bertanya dulu. Teks yang dibacanya di proyek atau halaman web juga dapat memengaruhi tindakannya.

Agen lain dijalankan tanpa opsi semacam itu dan mengikuti pengaturannya sendiri.

## Cara bekerja dengan agen sendiri

Agen sendiri bekerja dengan model di komputer atau server Anda (cara memulainya: [Pengaturan](Settings.md#cara-menjalankan-agen-sendiri-dengan-model-sendiri)). Alih-alih terminal, kanal menampilkan percakapan yang digambar oleh aplikasi itu sendiri.

![Agen sendiri di Flow](../../img/flow-local.png)

1. Buat kanal (atau buka ⚙ kanal yang sudah ada) dan pilih agen <kbd>Agen sendiri</kbd>.
2. Tulis tugasnya dan tekan <kbd>Enter</kbd> (<kbd>Shift+Enter</kbd> membuat baris baru).
3. Agen sendiri melihat daftar, membaca, dan mencari file di folder kanal; setiap tindakan tampil di bawah jawaban, klik untuk melihat hasilnya.
4. Sebelum mengubah file, agen menunjukkan perubahannya (merah: yang dihapus, hijau: yang ditambahkan), dan sebelum menjalankan perintah, ia menunjukkan perintahnya. Tekan <kbd>Izinkan</kbd> atau <kbd>Tolak</kbd>, atau izinkan tindakan seperti itu untuk sisa percakapan.
5. <kbd>Hentikan</kbd> menyela jawaban saat ini. <kbd>Percakapan baru</kbd> memulai dari awal, dan percakapan sebelumnya tetap ada di daftar di atas percakapan: pilih salah satu untuk kembali ke sana. Ikon tempat sampah di sebelahnya menghapus percakapan yang terbuka.

Agen tetap berada di dalam folder kanal. Di bagian bawah terlihat berapa banyak memori percakapan yang terpakai dan seberapa cepat model menulis. Saat memori habis, bagian percakapan yang paling lama dipersingkat dengan sendirinya. Percakapan disimpan terenkripsi di profil.

Percakapan milik proyek, bukan kanal: percakapan tampil di setiap kanal dengan folder yang sama, dan jika sinkronisasi percakapan aktif, juga di kanal proyek ini di komputer Anda yang lain ([cara mengaktifkannya](Settings.md#cara-menyinkronkan-percakapan-agen-sendiri-antarkomputer-anda)). Proyek dikenali dari repositori git (alamat `origin`-nya), atau tanpa git dari nama folder. Jika nama folder di komputer lain berbeda, isi <kbd>Proyek untuk percakapan</kbd> yang sama di ⚙ kanal pada keduanya. Percakapan yang dilanjutkan di dua komputer saat keduanya tidak saling melihat menjadi dua: yang kedua ditandai "cabang dari komputer lain".

## Cara menempelkan perintah siap pakai

1. Di judul kanal, klik <kbd>Perintah</kbd>.
2. Pilih perintah — teks masuk ke terminal agen (dan langsung dikirim jika diatur demikian).
3. Perintah buatan Anda sendiri — <kbd>Edit perintah…</kbd> di menu yang sama (membuka “Pengaturan → Flow”).

## Cara memulai sesi baru atau melanjutkan sesi sebelumnya

Percakapan yang panjang membuat agen kelelahan: mereka lebih sering bingung dan mengarang. Saat itu lebih baik memulai sesi baru — sesi lama tidak hilang.

1. Klik ⋯ di samping nama kanal (atau klik kanan kanal).
2. Pilih <kbd>Sesi baru</kbd> — agen dimulai ulang dengan percakapan kosong. Jika agen sedang bekerja, aplikasi bertanya dulu.
3. Untuk kembali ke sesi sebelumnya — <kbd>Lanjutkan sesi…</kbd>: daftar menampilkan judul tiap sesi (kata-kata pertama percakapan), kapan terjadinya, dan seberapa besar. Klik yang Anda perlukan.
4. Tidak ingin kehilangan percakapan, tetapi agen sudah mulai melantur — <kbd>Ringkas percakapan</kbd>: agen menceritakan ulang secara singkat untuk dirinya sendiri apa yang sudah terjadi.

Saat percakapan menjadi panjang, bilah samar dengan tombol yang sama muncul di atas terminal; sembunyikan dengan ✕.

![Memilih sesi](../../img/flow-session-menu.png)

Di menu yang sama ada <kbd>Salin ID sesi</kbd> (untuk membuka percakapan ini di terminal biasa), <kbd>Buka folder proyek</kbd>, dan <kbd>Duplikat kanal</kbd> — agen kedua di folder yang sama.

## Cara menempelkan tangkapan layar, video, atau file apa pun

1. Salin tangkapan layar (atau file di pengelola file).
2. Klik di terminal agen dan tekan <kbd>Ctrl+V</kbd> — atau cukup seret file ke jendela agen.
3. Jalur file muncul di baris input agen — tambahkan apa yang harus dilakukan dengannya, lalu kirim.

File apa pun bisa: HTML, CSS, spreadsheet, PDF, arsip. Agen membacanya sendiri. Dari video, aplikasi juga mengambil 8 bingkai — agen bisa melihat gambar, tetapi tidak bisa melihat video. File yang ditempelkan disimpan di folder milik aplikasi dan terhapus sendiri setelah 7 hari.

## Cara memindahkan percakapan ke agen lain

1. Di menu kanal ⋯ pilih <kbd>Ekspor percakapan…</kbd>, klik percakapannya, lalu pilih folder. Di sana muncul folder berisi percakapan: `conversation.md` (seluruh percakapan sebagai teks), `media/` (gambar, suara, video), dan `original/` (file milik agen itu sendiri).
2. Di kanal agen lain — <kbd>Impor percakapan…</kbd> dan pilih `conversation.md` dari folder itu. Agen menerima percakapan dan melanjutkan dari sana.
3. Jika diimpor ke agen yang sama (misalnya di komputer lain), percakapan dipulihkan persis seperti semula.

**Dari ChatGPT, Claude.ai, atau Gemini.** Unduh dulu data Anda di layanan itu sendiri:

- ChatGPT — “Pengaturan → Kontrol data → Ekspor data”, arsipnya dikirim lewat email;
- Claude.ai — “Pengaturan → Privasi → Ekspor data”;
- Gemini — [Google Takeout](https://takeout.google.com), hanya “Aktivitas Saya” → “Aplikasi Gemini” (JSON lebih andal daripada HTML).

Lalu di kanal — <kbd>Impor percakapan…</kbd>, pilih `.zip` yang diunduh, dan klik percakapannya di daftar.

Yang ikut pindah: ChatGPT — teks, gambar, dan suara; Claude.ai — teks dan isi dokumen terlampir (arsipnya tidak berisi gambar, hanya namanya); Gemini — permintaan, jawaban, dan file terlampir. Gemini menyimpan permintaan satu per satu, bukan percakapan: aplikasi menyusunnya menjadi percakapan berdasarkan tautan percakapan, dan jika tidak ada, berdasarkan waktu (jeda lebih dari 30 menit memulai percakapan baru).

> Hasil ekspor berupa file biasa tanpa enkripsi. Sebelum memberikannya kepada orang lain, periksa apakah ada kata sandi atau kunci di dalamnya.

## Cara membuka terminal di samping agen

1. Agen harus berjalan di tmux. Di judul kanal, klik tombol bagi layar.
2. Pilih <kbd>Terminal di kanan</kbd> atau <kbd>Terminal di bawah</kbd> — shell terbuka di folder proyek.
3. Berpindah antarbagian dengan mouse. Tutup dengan `exit`; agen tetap bekerja.

## Cara melihat apa yang diubah agen

1. Di judul kanal, klik <kbd>Perubahan</kbd>.
2. Di bagian atas — commit yang menjadi titik awal perhitungan perubahan dan berapa commit yang dibuat agen; di bawah — file (`+` baris ditambahkan, `−` dihapus, “baru” — belum ada di git).
3. Klik file untuk membentangkan atau menciutkan perubahannya. Tutup dengan ✕.

![Perubahan sesi ini](../../img/flow-diff.png)

Titik awalnya adalah keadaan folder saat agen terakhir dimulai. Ini hanya untuk dilihat: tidak ada yang dikembalikan.

## Berapa biaya agen

Sekilas — di sebelah kanan, tanpa klik: kartu “Token” menampilkan token baru (yang dibaca agen untuk pertama kalinya dan yang ditulisnya), output, berapa yang dibaca ulang dari cache, dan jumlah untuk periode yang dipilih di “Kontrol” (<kbd>Hari ini</kbd>, <kbd>7 hari</kbd>, <kbd>30 hari</kbd>), dan cincin menunjukkan berapa banyak input yang dibaca agen dari cache (makin banyak, makin murah). Dibaca ulang dari cache adalah seluruh percakapan yang dibaca ulang agen sebelum setiap balasan: dengan mudah mencapai puluhan juta per hari tetapi biayanya sepuluh kali lebih murah, sehingga tidak ditambahkan ke token. “Minggu” menampilkan token baru untuk setiap hari dalam 7 hari terakhir, batang hari ini adalah yang terakhir. Angka diperbarui setiap dua menit.

Secara rinci:

1. Di kartu “Kontrol” di sebelah kanan, klik <kbd>Biaya</kbd>.
2. Pilih periode: <kbd>Hari ini</kbd>, <kbd>7 hari</kbd>, atau <kbd>30 hari</kbd>.
3. Anda melihat total, token per hari dan per model. Harga model diubah di “Pengaturan → Flow → Harga model”.

![Biaya agen](../../img/flow-costs.png)

Untuk saat ini biaya hanya dihitung untuk Claude Code. Dengan langganan Pro/Max, token tidak ditagih — ini adalah perkiraan dengan harga API.

## Cara menemukan sesuatu dalam percakapan dengan agen

1. Klik kolom <kbd>Cari percakapan</kbd> di kartu atas atau tekan <kbd>Ctrl+Shift+F</kbd> (juga berfungsi di terminal).
2. Ketik kata atau frasa — mulai dari 2 karakter. Huruf besar/kecil tidak berpengaruh.
3. Daftar menampilkan siapa yang mengatakannya (<kbd>Anda</kbd> atau <kbd>Agen</kbd>), proyek, dan waktunya. Pilih baris dengan ↑↓ dan tekan <kbd>Enter</kbd> (atau klik).
4. Percakapan terbuka di tengah pada tempat yang ditemukan, dengan kecocokan disorot. Tutup dengan ✕.

![Cari percakapan](../../img/flow-search.png)

Pencarian mencakup semua percakapan dengan Claude Code di komputer ini, meskipun log percakapan nonaktif. Pencarian pertama mungkin memakan waktu sedetik.

## Cara waktu kerja agen dihitung

Selama agen bekerja atau Anda menulis kepadanya, obrolan menampilkan timer tugas “kanal · agen” yang berjalan. Jika agen dan Anda sama-sama diam lebih dari 5 menit, timer berhenti pada tindakan terakhir dan mulai lagi saat pekerjaan berlanjut. Satu tugas per kanal per hari.

- Waktu ini tidak masuk ke laporan, karena laporan berisi pekerjaan Anda sendiri. Waktu, commit, dan biaya setiap kanal ada di <kbd>Statistik</kbd> → <kbd>Agen</kbd>.
- Tidak ingin menghitung kanal ini hari ini — klik “Selesaikan” pada tugasnya di obrolan.
- Untuk menonaktifkannya sepenuhnya — “Pengaturan → Flow → Catat waktu kerja agen”.

## Cara menyalin jawaban agen yang panjang

Pilihan di terminal itu sendiri tidak melewati layar yang terlihat, sehingga keluaran panjang hanya tersalin sebagian. Untuk mengambil semuanya:

1. Klik <kbd>Teks kanal</kbd> (ikon salin di atas terminal).
2. Jendela terbuka berisi seluruh riwayat kanal sebagai teks biasa, digulir ke bawah — ke yang terbaru.
3. Pilih yang perlu dengan mouse (boleh menggulir sambil memilih) — langsung tersalin; atau klik <kbd>Salin semua</kbd>.
4. <kbd>Esc</kbd> atau <kbd>Tutup</kbd> — kembali ke terminal.

Baris panjang di teks ini tidak terpotong oleh lebar layar, dan tabel dari agen menjadi tabel sungguhan setelah ditempel ke chat.

## Tombol di terminal

- <kbd>Ctrl+C</kbd> berfungsi seperti di terminal mana pun: menginterupsi agen;
- <kbd>Ctrl+Shift+C</kbd> menyalin pilihan, <kbd>Ctrl+V</kbd> atau <kbd>Ctrl+Shift+V</kbd> menempel;
- tombol tengah mouse menempelkan apa yang terakhir Anda pilih (di sini atau di aplikasi lain) — sekali; tombol kanan tidak menempelkan apa pun di terminal;
- <kbd>Ctrl+1</kbd>…<kbd>Ctrl+9</kbd> berpindah kanal, <kbd>F1</kbd> membuka bantuan ini.
- Gulir output: roda mouse atau <kbd>PageUp</kbd> / <kbd>Shift+PageUp</kbd>; <kbd>PageDown</kbd> atau <kbd>q</kbd> membawa Anda kembali ke bawah. Di Claude Code dan program layar penuh lain yang menangani mouse sendiri, programlah yang menggulir.
- Mulai mengetik saat riwayat tergulir ke atas — terminal melompat kembali ke bawah dan teks masuk ke program.
- <kbd>Perintah</kbd>, <kbd>Perubahan</kbd>, dan <kbd>Biaya</kbd> hanya ada di kanal agen, tidak di terminal biasa.

## Jika terjadi masalah

- **Claude Code gelap di tema terang** (pesan Anda tampil sebagai bilah abu-abu gelap). Aplikasi memulai Claude Code dengan tema yang sama seperti tema aplikasi — terang atau gelap — dengan mempertahankan varian Anda (misalnya, ramah buta warna). Agen mengambil temanya saat dimulai, jadi jika agen dimulai dengan tema lain (sebelum pembaruan atau pergantian tema), bilah dengan <kbd>Mulai ulang</kbd> muncul di atas terminal — tekan; percakapan akan berlanjut.

- **Kata-kata yang tidak Anda kirim muncul di percakapan agen** (misalnya, nama tombol dari halaman lain). Tempelan hanya sampai ke agen tepat setelah Anda menekan di terminal — klik tengah, <kbd>Ctrl+V</kbd>, <kbd>Ctrl+Shift+V</kbd>, atau <kbd>Shift+Insert</kbd>. Jika kata-kata seperti itu masih muncul, laporkan apa yang Anda lakukan tepat sebelumnya dan kirim log (<kbd>Pengaturan</kbd> → <kbd>Tentang</kbd> → <kbd>Buka folder log</kbd>): log menunjukkan kapan dan dari mana tempelan berasal (tanpa teksnya).

- **Git menulis “Another git process seems to be running… index.lock”.** Jika tidak ada git yang berjalan sekarang, hapus `.git/index.lock` di folder proyek dan coba lagi.
- **Kanal langsung berakhir (titik merah).** Baca terminal. Biasanya agen belum diinstal atau belum masuk: mulai lagi di kanal dan masuk sesuai permintaan agen.
- **“Tidak dapat memulai…”.** Program agen tidak ada. Instal atau pilih agen lain di ⚙.
- **“Folder proyek tidak tersedia”.** Drive berisi proyek Anda tidak tersambung. Sambungkan dan tekan ↻ <kbd>Segarkan</kbd>.
- **File baru tidak ditampilkan.** Daftar diperbarui saat Anda kembali ke jendela aplikasi, atau dengan ↻.
- **Agen langsung tertutup lalu dimulai lagi.** Ini wajar: tidak ada percakapan untuk dilanjutkan di folder ini, jadi aplikasi memulai agen dengan percakapan baru.
- **Agen tidak ada atau belum masuk.** Lihat Pengaturan → Agen: di sana ditampilkan status setiap agen dan ada tombol <kbd>Instal</kbd>.
- **⚠ di samping server yang berfungsi.** Server meminta kata sandi atau kunci yang tidak dapat dimasukkan aplikasi. Periksa bahwa `git push` berfungsi di terminal tanpa kata sandi (misalnya dengan kunci SSH).
- **“Agen menunggu” muncul saat agen masih bekerja.** Agen tidak mencetak apa pun selama beberapa waktu (misalnya menunggu jaringan). Ini jarang terjadi; notifikasi dapat dinonaktifkan di pengaturan.
- **Agen berhenti sendiri.** Tanpa tmux, agen berhenti saat profil terkunci atau aplikasi ditutup; setelah Anda masuk, agen dimulai lagi dengan sendirinya dan melanjutkan percakapan (kecuali “Pulihkan agen setelah dimulai ulang” nonaktif). Agar agen tetap berjalan, instal paket `tmux` dan periksa sakelarnya di “Pengaturan → Flow”.
- **Tidak bisa memilih teks dengan mouse.** Di tmux, mouse menggulir dan berpindah panel; tahan <kbd>Shift</kbd> saat memilih.
- **Tidak ada tombol bagi layar.** Agen berjalan tanpa tmux. Aktifkan tmux di pengaturan dan mulai kanal lagi.
- **“Folder kanal tidak ada di git” di perubahan.** Perubahan hanya ditampilkan untuk folder dengan git.
- **“Model tidak berjalan” di kanal agen sendiri.** Tekan <kbd>Mulai</kbd> di strip itu atau di “Pengaturan → Agen sendiri”.
- **Agen sendiri menulis “Memori video atau memori utama tidak cukup”.** Kurangi memori percakapan di “Pengaturan → Agen sendiri” atau pilih model yang lebih kecil (misalnya Q3, bukan Q4).
- **Agen sendiri menjawab sangat lambat.** Model tidak muat di kartu grafis dan sebagian berjalan di prosesor. Kurangi memori percakapan, tutup program lain yang memakai kartu grafis, atau pilih model yang lebih kecil.
- **Pencarian tidak menemukan apa pun.** Untuk saat ini hanya percakapan dengan Claude Code yang dicari. Periksa apakah kata dieja seperti di percakapan.
- **Timer agen berjalan padahal saya tidak bekerja.** Agen sedang mencetak sesuatu (misalnya build yang lama) — itu adalah pekerjaannya. Hentikan agen ■ atau nonaktifkan pencatatan di pengaturan.
- **Obrolan menampilkan “Percakapan agen ini tidak dapat dibaca”.** Agen mengubah cara menyimpan percakapannya. Beralihlah ke <kbd>Terminal</kbd>: di sana semuanya berfungsi.
- **Obrolan tidak menampilkan jawaban yang ada di terminal.** Beberapa agen menulis jawaban hanya di akhir sebuah langkah; tunggu beberapa detik. Jika beberapa kanal dengan agen yang sama bekerja di satu folder, obrolan menampilkan percakapan terbaru; pilih yang Anda inginkan di menu ⋯ → <kbd>Lanjutkan sesi…</kbd>.
- **“Lanjutkan sesi…” menampilkan daftar kosong.** Belum pernah ada percakapan dengan agen ini di folder ini, atau agen mengubah cara menyimpan sesinya. “Sesi baru” dan “Lanjutkan yang terakhir” tetap berfungsi.
- **Tangkapan layar tidak tertempel.** Klik dulu di terminal agen. Jika di papan klip ada gambar tetapi tidak ada yang tertempel, simpan tangkapan layar sebagai file dan seret ke jendela.
- **Video masuk tanpa bingkai.** Sistem tidak punya codec untuk format ini. Agen tetap menerima jalur videonya; ubah ke MP4 atau WebM jika Anda memerlukan bingkainya.
- **“Ini bukan arsip ekspor…”.** Pilih `.zip` yang dikirim layanan, tanpa mengekstraknya. Untuk Gemini, Takeout harus menyertakan “Aktivitas Saya”.
- **“Percakapan dalam arsip tidak dapat dibaca…”.** Layanan mengubah format ekspornya. Laporkan di Issues di GitHub; sementara itu Anda bisa mengimpor percakapan sebagai teks: simpan sebagai file `.md` dan pilih di <kbd>Impor percakapan…</kbd>.
- **“tanpa harga” di biaya.** Model tidak ada di tabel harga — tambahkan di “Pengaturan → Flow → Harga model”.
- **Komputer mati atau tidak ada di jaringan.** Pastikan komputer menyala dan profilnya terbuka, kedua perangkat di jaringan atau VPN yang sama, dan firewall-nya mengizinkan port (UDP) yang tertera di Pengaturan → Akses ke Flow.
- **“Ya” dan “Tidak” tidak berfungsi.** Aplikasi tidak mengenali pilihannya dan tidak menebak. Pilih dengan tombol di bawah pertanyaan atau buka terminal.
