import 'package:dio/dio.dart';

import 'leave_models.dart';

enum LeaveFailure {
  forbidden,
  notFound,
  notPending,
  invalidRange,
  rangeTooLong,
  tooFarInPast,
  invalidAttachment,
  tooManyAttachments,
  invalidRequest,
  network,
  unknown,
}

class LeaveException implements Exception {
  const LeaveException(this.failure);

  final LeaveFailure failure;

  @override
  String toString() => 'LeaveException($failure)';
}

String leaveMessage(LeaveFailure failure) => switch (failure) {
  LeaveFailure.forbidden => 'Anda tidak berhak melakukan ini.',
  LeaveFailure.notFound => 'Surat izin tidak ditemukan.',
  LeaveFailure.notPending => 'Surat izin ini sudah diproses.',
  LeaveFailure.invalidRange => 'Tanggal selesai harus setelah tanggal mulai.',
  LeaveFailure.rangeTooLong => 'Izin paling lama 30 hari.',
  LeaveFailure.tooFarInPast => 'Tanggal mulai paling lambat 30 hari yang lalu.',
  LeaveFailure.invalidAttachment => 'Lampiran tidak valid. Unggah ulang.',
  LeaveFailure.tooManyAttachments => 'Maksimal 5 lampiran.',
  LeaveFailure.invalidRequest => 'Periksa kembali isian Anda.',
  LeaveFailure.network => 'Tidak dapat terhubung ke server.',
  LeaveFailure.unknown => 'Terjadi kesalahan. Coba lagi.',
};

/// Leave request endpoints on the authenticated [Dio].
class LeaveApi {
  LeaveApi(this._dio);

  final Dio _dio;

  Future<LeaveRequestPage> list({
    LeaveStatus? status,
    String? studentId,
    String? cursor,
  }) => _call(() async {
    final res = await _dio.get<Map<String, Object?>>(
      '/v1/leave-requests',
      queryParameters: {
        'status': ?status?.wire,
        'student_id': ?studentId,
        'cursor': ?cursor,
      },
    );
    return LeaveRequestPage.fromJson(res.data!);
  });

  Future<LeaveRequestDetail> detail(String id) => _call(() async {
    final res = await _dio.get<Map<String, Object?>>('/v1/leave-requests/$id');
    return LeaveRequestDetail.fromJson(res.data!);
  });

  Future<LeaveRequestDetail> create(LeaveDraft draft) => _call(() async {
    final res = await _dio.post<Map<String, Object?>>(
      '/v1/leave-requests',
      data: draft.toJson(),
    );
    return LeaveRequestDetail.fromJson(res.data!);
  });

  Future<LeaveRequestDetail> cancel(String id) => _call(() async {
    final res = await _dio.post<Map<String, Object?>>(
      '/v1/leave-requests/$id/cancel',
    );
    return LeaveRequestDetail.fromJson(res.data!);
  });

  Future<LeaveRequestDetail> review(
    String id, {
    required bool approve,
    String? note,
  }) => _call(() async {
    final res = await _dio.post<Map<String, Object?>>(
      '/v1/leave-requests/$id/review',
      data: {
        'decision': approve ? 'approved' : 'rejected',
        if (note != null && note.trim().isNotEmpty) 'note': note.trim(),
      },
    );
    return LeaveRequestDetail.fromJson(res.data!);
  });

  Future<T> _call<T>(Future<T> Function() run) async {
    try {
      return await run();
    } on DioException catch (e) {
      throw LeaveException(leaveFailureFrom(e));
    }
  }
}

LeaveFailure leaveFailureFrom(DioException e) {
  final status = e.response?.statusCode;
  if (status == null) {
    return switch (e.type) {
      DioExceptionType.connectionError ||
      DioExceptionType.connectionTimeout ||
      DioExceptionType.receiveTimeout ||
      DioExceptionType.sendTimeout => LeaveFailure.network,
      _ => LeaveFailure.unknown,
    };
  }
  final data = e.response?.data;
  final type = data is Map ? data['type'] as String? : null;
  final slug = type?.split('/').last;
  return switch ((status, slug)) {
    (_, 'not-pending') => LeaveFailure.notPending,
    (_, 'invalid-date-range') => LeaveFailure.invalidRange,
    (_, 'range-too-long') => LeaveFailure.rangeTooLong,
    (_, 'too-far-in-past') => LeaveFailure.tooFarInPast,
    (_, 'invalid-attachment') => LeaveFailure.invalidAttachment,
    (_, 'too-many-attachments') => LeaveFailure.tooManyAttachments,
    (400, _) => LeaveFailure.invalidRequest,
    (403, _) => LeaveFailure.forbidden,
    (404, _) => LeaveFailure.notFound,
    _ => LeaveFailure.unknown,
  };
}
