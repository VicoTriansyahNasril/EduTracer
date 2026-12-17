import 'package:dio/dio.dart';

import 'guardian_models.dart';

enum GuardianFailure {
  invalidCode,
  tooManyAttempts,
  forbidden,
  network,
  unknown,
}

class GuardianException implements Exception {
  const GuardianException(this.failure);

  final GuardianFailure failure;

  @override
  String toString() => 'GuardianException($failure)';
}

/// Indonesian message for a failure.
String guardianMessage(GuardianFailure failure) => switch (failure) {
  GuardianFailure.invalidCode =>
    'Kode undangan salah, sudah dipakai atau kedaluwarsa. Minta kode baru '
        'ke sekolah.',
  GuardianFailure.tooManyAttempts =>
    'Terlalu banyak percobaan. Coba lagi beberapa menit lagi.',
  GuardianFailure.forbidden =>
    'Hanya akun orang tua yang dapat menautkan anak.',
  GuardianFailure.network => 'Tidak dapat terhubung ke server.',
  GuardianFailure.unknown => 'Terjadi kesalahan. Coba lagi.',
};

/// Parent ↔ child links on the authenticated [Dio].
class GuardiansApi {
  GuardiansApi(this._dio);

  final Dio _dio;

  /// The caller's linked children, by name.
  Future<List<Child>> children() => _call(() async {
    final res = await _dio.get<List<Object?>>('/v1/me/children');
    return [
      for (final c in res.data!) Child.fromJson(c! as Map<String, Object?>),
    ];
  });

  /// Links the child of invite [code] (case and dashes ignored).
  Future<Child> link(String code) => _call(() async {
    final res = await _dio.post<Map<String, Object?>>(
      '/v1/guardianships',
      data: {'code': code.trim()},
    );
    return Child.fromJson(res.data!);
  });

  Future<T> _call<T>(Future<T> Function() run) async {
    try {
      return await run();
    } on DioException catch (e) {
      throw GuardianException(guardianFailureFrom(e));
    }
  }
}

GuardianFailure guardianFailureFrom(DioException e) {
  final status = e.response?.statusCode;
  if (status == null) {
    return switch (e.type) {
      DioExceptionType.connectionError ||
      DioExceptionType.connectionTimeout ||
      DioExceptionType.receiveTimeout ||
      DioExceptionType.sendTimeout => GuardianFailure.network,
      _ => GuardianFailure.unknown,
    };
  }
  final data = e.response?.data;
  final type = data is Map ? data['type'] as String? : null;
  final slug = type?.split('/').last;
  return switch ((status, slug)) {
    (_, 'invalid-invite-code') => GuardianFailure.invalidCode,
    (429, _) => GuardianFailure.tooManyAttempts,
    (403, _) => GuardianFailure.forbidden,
    (400, _) => GuardianFailure.invalidCode,
    _ => GuardianFailure.unknown,
  };
}
