# EduTracer Mobile (Flutter)

Satu aplikasi untuk orang tua, guru/wali kelas, dan siswa.

```
lib/
├── main.dart              # entry point: membuat ApiClient lalu menjalankan app
├── app/                   # MaterialApp.router, GoRouter, tema
├── core/                  # konfigurasi (--dart-define), jaringan (Dio)
└── features/<fitur>/      # per fitur: data/ (repository) + presentation/ (cubit/bloc, halaman)
```

- State management: `flutter_bloc` (Cubit/Bloc), navigasi: `go_router`, HTTP: `dio`.
- Token disimpan di `flutter_secure_storage` (mulai M1).
- URL API: `--dart-define=API_BASE_URL=...` (default `http://10.0.2.2:8100` untuk emulator Android).

```bash
just dev-mobile          # dari root repo
flutter analyze && flutter test
```
