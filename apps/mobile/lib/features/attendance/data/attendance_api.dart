import 'package:dio/dio.dart';

import 'attendance_models.dart';

enum AttendanceFailure {
  forbidden,
  notFound,
  closed,
  alreadyOpen,
  invalidQr,
  notEnrolled,
  invalidRequest,
  network,
  unknown,
}

class AttendanceException implements Exception {
  const AttendanceException(this.failure);

  final AttendanceFailure failure;

  @override
  String toString() => 'AttendanceException($failure)';
}

/// Indonesian message for a failure, shown in snackbars and error views.
String attendanceMessage(AttendanceFailure failure) => switch (failure) {
  AttendanceFailure.forbidden => 'Anda tidak berhak melakukan ini.',
  AttendanceFailure.notFound => 'Sesi presensi tidak ditemukan.',
  AttendanceFailure.closed => 'Sesi presensi sudah ditutup.',
  AttendanceFailure.alreadyOpen =>
    'Masih ada sesi lain mapel ini yang terbuka. Tutup dulu sesi itu.',
  AttendanceFailure.invalidQr =>
    'Kode QR tidak valid atau kedaluwarsa. Pindai kode terbaru.',
  AttendanceFailure.notEnrolled => 'Anda tidak terdaftar di kelas ini.',
  AttendanceFailure.invalidRequest => 'Permintaan tidak valid.',
  AttendanceFailure.network => 'Tidak dapat terhubung ke server.',
  AttendanceFailure.unknown => 'Terjadi kesalahan. Coba lagi.',
};

/// Attendance endpoints (`/v1/attendance/*`) on the authenticated [Dio].
class AttendanceApi {
  AttendanceApi(this._dio);

  final Dio _dio;

  /// Opens (or returns the existing) session of a class subject.
  Future<SessionDetail> openSession({
    required String classSubjectId,
    String? scheduleId,
    required AttendanceMethod method,
  }) => _call(() async {
    final res = await _dio.post<Map<String, Object?>>(
      '/v1/attendance/sessions',
      data: {
        'class_subject_id': classSubjectId,
        'schedule_id': ?scheduleId,
        'method': method.wire,
      },
    );
    return SessionDetail.fromJson(res.data!);
  });

  Future<SessionDetail> session(String id) => _call(() async {
    final res = await _dio.get<Map<String, Object?>>(
      '/v1/attendance/sessions/$id',
    );
    return SessionDetail.fromJson(res.data!);
  });

  Future<SessionDetail> saveRecords(
    String sessionId,
    Map<String, AttendanceStatus> statuses,
  ) => _call(() async {
    final res = await _dio.put<Map<String, Object?>>(
      '/v1/attendance/sessions/$sessionId/records',
      data: {
        'records': [
          for (final e in statuses.entries)
            {'student_id': e.key, 'status': e.value.wire},
        ],
      },
    );
    return SessionDetail.fromJson(res.data!);
  });

  Future<SessionDetail> close(String sessionId) => _call(() async {
    final res = await _dio.post<Map<String, Object?>>(
      '/v1/attendance/sessions/$sessionId/close',
    );
    return SessionDetail.fromJson(res.data!);
  });

  Future<QrToken> qrToken(String sessionId) => _call(() async {
    final res = await _dio.get<Map<String, Object?>>(
      '/v1/attendance/sessions/$sessionId/qr',
    );
    return QrToken.fromJson(res.data!);
  });

  Future<ScanResult> scan(String token) => _call(() async {
    final res = await _dio.post<Map<String, Object?>>(
      '/v1/attendance/scan',
      data: {'token': token},
    );
    return ScanResult.fromJson(res.data!);
  });

  /// The caller's records, or a linked child's ([studentId], parents).
  Future<MyRecordPage> myRecords({String? cursor, String? studentId}) =>
      _call(() async {
        final res = await _dio.get<Map<String, Object?>>(
          '/v1/attendance/me/records',
          queryParameters: {'cursor': ?cursor, 'student_id': ?studentId},
        );
        return MyRecordPage.fromJson(res.data!);
      });

  Future<StatusCounts> myRecap({String? studentId}) => _call(() async {
    final res = await _dio.get<Map<String, Object?>>(
      '/v1/attendance/me/recap',
      queryParameters: {'student_id': ?studentId},
    );
    return StatusCounts.fromJson(res.data!['counts']! as Map<String, Object?>);
  });

  Future<T> _call<T>(Future<T> Function() run) async {
    try {
      return await run();
    } on DioException catch (e) {
      throw AttendanceException(failureFrom(e));
    }
  }
}

AttendanceFailure failureFrom(DioException e) {
  final status = e.response?.statusCode;
  if (status == null) {
    return switch (e.type) {
      DioExceptionType.connectionError ||
      DioExceptionType.connectionTimeout ||
      DioExceptionType.receiveTimeout ||
      DioExceptionType.sendTimeout => AttendanceFailure.network,
      _ => AttendanceFailure.unknown,
    };
  }
  final data = e.response?.data;
  final type = data is Map ? data['type'] as String? : null;
  final slug = type?.split('/').last;
  return switch ((status, slug)) {
    (_, 'invalid-qr') => AttendanceFailure.invalidQr,
    (_, 'not-enrolled') => AttendanceFailure.notEnrolled,
    (_, 'session-closed') => AttendanceFailure.closed,
    (_, 'session-already-open') => AttendanceFailure.alreadyOpen,
    (400, _) => AttendanceFailure.invalidRequest,
    (403, _) => AttendanceFailure.forbidden,
    (404, _) => AttendanceFailure.notFound,
    (409, _) => AttendanceFailure.closed,
    _ => AttendanceFailure.unknown,
  };
}
