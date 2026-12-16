# Statistik

## Apa halaman ini

Ringkasan pekerjaan Anda untuk satu hari, minggu, bulan, 90 hari, atau periode kustom. Periode dihitung dari hari yang dipilih di kalender sebelah kanan. Sakelar di atas kartu: <kbd>Pekerjaan saya</kbd> — hanya tugas Anda dari obrolan dan acara; <kbd>Agen</kbd> — pekerjaan agen AI di kanal Flow, secara terpisah.

## Cara memilih periode atau hari

1. Di kanan atas — <kbd>Hari</kbd> · <kbd>Minggu</kbd> · <kbd>Bulan</kbd> · <kbd>90 hari</kbd> · <kbd>Kustom</kbd>. Satu minggu berlangsung dari Senin sampai Minggu, satu bulan adalah bulan kalender.
2. Pilih hari mana pun di kalender sebelah kanan — statistik menampilkan hari, minggu, atau bulan tempat hari itu berada.
3. Panah ‹ › di samping label periode berpindah ke periode sebelumnya dan berikutnya.
4. <kbd>Kustom</kbd> — atur tanggal di kolom “dari … sampai …” (`01/11/2026` atau dengan tombol kalender di kolom), atau klik hari awal di kalender lalu hari akhir dengan <kbd>Shift</kbd>. Periode disorot di kalender.

## Cara membaca satu hari

1. Pilih <kbd>Hari</kbd> dan satu hari di kalender.
2. “Tugas hari ini” adalah skala jam: satu baris per tugas, batang menunjukkan kapan tugas berjalan, jumlahnya ada di kanan. ✓ — tugas sudah selesai. Arahkan kursor ke batang untuk melihat waktunya.
3. Kartu “Tugas pertama dan terakhir” menunjukkan kapan hari kerja dimulai dan berakhir.
4. Tab <kbd>Agen</kbd> menampilkan skala yang sama per kanal Flow.

![Satu hari](../../img/stats-day.png)

## Cara membaca grafik waktu

1. Batang — waktu kerja per hari: waktu ketika setidaknya satu tugas berjalan.
2. Garis berwarna aksen kedua — median 7 hari, yang dihitung hanya dari hari-hari Anda bekerja (hari libur tidak menariknya ke nol). Nilai terbarunya ada di ujung garis.
3. Arahkan kursor ke suatu hari (atau capai dengan <kbd>Tab</kbd>) — tooltip menampilkan waktu kerja, median, dan total waktu tugas untuk hari itu. Waktu tugas melebihi waktu kerja jika tugas berjalan bersamaan: setiap tugas dihitung penuh.
4. Di bawah — “Aktivitas per hari”: entri obrolan, tugas yang dimulai dan diselesaikan; arahkan kursor ke suatu hari untuk melihat angkanya.

## Cara membaca statistik agen

1. Tekan <kbd>Agen</kbd> di atas kartu — pilihan ini diingat.
2. Kartu: total waktu agen, berapa hari agen bekerja, commit, dan biaya untuk periode tersebut (perkiraan berdasarkan harga di <kbd>Pengaturan → Flow</kbd>).
3. Grafik — waktu aktif agen per hari; arahkan kursor ke suatu hari untuk melihat kanal mana yang bekerja.
4. Tabel — setiap kanal: waktu, hari, commit, biaya.

## Jika terjadi masalah

- **Grafik waktu kosong.** Tidak ada waktu yang dicatat dalam periode itu — mulai timer ▶ di bawah entri obrolan.
- **Tanda hubung di kolom “Biaya”.** Kanal ditutup (log biayanya sudah hilang) atau agennya bukan Claude Code.
- **“*” di samping biaya atau “≥” sebelum total.** “*” — beberapa kanal terbuka di satu folder dan berbagi log biaya Claude Code (folder dihitung sekali dalam total). “≥” — tidak semuanya masuk ke total: beberapa kanal ditutup atau suatu model tidak memiliki harga di <kbd>Pengaturan → Flow</kbd>; arahkan kursor ke kartu untuk melihat detailnya.
- **Skala hari kosong.** Tidak ada waktu yang dicatat pada hari itu — pilih hari lain di kalender atau tekan ‹.
