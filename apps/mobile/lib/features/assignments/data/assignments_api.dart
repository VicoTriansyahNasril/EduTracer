import 'package:dio/dio.dart';

import 'assignment_models.dart';

enum AssignmentFailure {
  forbidden,
  notFound,
  alreadyGraded,
  pastDue,
  hasSubmissions,
  invalidAttachment,
  tooManyAttachments,
  fileTooLarge,
  unsupportedFile,
  scoreOutOfRange,
  scoreAboveMax,
  dueInPast,
  emptySubmission,
  inactiveYear,
  storageUnavailable,
  uploadFailed,
  invalidRequest,
  network,
  unknown,
}

class AssignmentException implements Exception {
  const AssignmentException(this.failure);

  final AssignmentFailure failure;

  @override
  String toString() => 'AssignmentException($failure)';
}

/// Indonesian message for a failure, shown in snackbars and error views.
String assignmentMessage(AssignmentFailure failure) => switch (failure) {
  AssignmentFailure.forbidden => 'Anda tidak berhak melakukan ini.',
  AssignmentFailure.notFound => 'Tugas tidak ditemukan.',
  AssignmentFailure.alreadyGraded =>
    'Tugas sudah dinilai dan tidak bisa dikumpulkan ulang.',
  AssignmentFailure.pastDue => 'Tenggat sudah lewat.',
  AssignmentFailure.hasSubmissions =>
    'Tugas yang sudah ada pengumpulannya tidak bisa dihapus.',
  AssignmentFailure.invalidAttachment => 'Lampiran tidak valid. Unggah ulang.',
  AssignmentFailure.tooManyAttachments => 'Maksimal 10 lampiran.',
  AssignmentFailure.fileTooLarge => 'File terlalu besar (maksimal 20 MB).',
  AssignmentFailure.unsupportedFile =>
    'Jenis file tidak didukung. Gunakan PDF, gambar, dokumen Office, teks '
        'atau ZIP.',
  AssignmentFailure.scoreOutOfRange => 'Nilai di luar rentang.',
  AssignmentFailure.scoreAboveMax =>
    'Ada nilai yang lebih tinggi dari nilai maksimum baru.',
  AssignmentFailure.dueInPast => 'Tenggat harus di masa depan.',
  AssignmentFailure.emptySubmission => 'Isi catatan atau lampirkan file.',
  AssignmentFailure.inactiveYear => 'Tahun ajaran kelas ini tidak aktif.',
  AssignmentFailure.storageUnavailable =>
    'Penyimpanan file belum tersedia. Hubungi admin sekolah.',
  AssignmentFailure.uploadFailed => 'Gagal mengunggah file. Coba lagi.',
  AssignmentFailure.invalidRequest => 'Periksa kembali isian Anda.',
  AssignmentFailure.network => 'Tidak dapat terhubung ke server.',
  AssignmentFailure.unknown => 'Terjadi kesalahan. Coba lagi.',
};

/// Assignment, submission and file endpoints on the authenticated [Dio].
class AssignmentsApi {
  AssignmentsApi(this._dio);

  final Dio _dio;

  Future<List<TeachingItem>> myClassSubjects() => _call(() async {
    final res = await _dio.get<List<Object?>>('/v1/me/class-subjects');
    return [
      for (final i in res.data!)
        TeachingItem.fromJson(i! as Map<String, Object?>),
    ];
  });

  /// Visible assignments, or a linked child's ([studentId], parents).
  Future<AssignmentPage> list({String? cursor, String? studentId}) =>
      _call(() async {
        final res = await _dio.get<Map<String, Object?>>(
          '/v1/assignments',
          queryParameters: {'cursor': ?cursor, 'student_id': ?studentId},
        );
        return AssignmentPage.fromJson(res.data!);
      });

  Future<AssignmentDetail> detail(String id, {String? studentId}) =>
      _call(() async {
        final res = await _dio.get<Map<String, Object?>>(
          '/v1/assignments/$id',
          queryParameters: {'student_id': ?studentId},
        );
        return AssignmentDetail.fromJson(res.data!);
      });

  Future<AssignmentDetail> create(AssignmentDraft draft) => _call(() async {
    final res = await _dio.post<Map<String, Object?>>(
      '/v1/assignments',
      data: draft.toJson(),
    );
    return AssignmentDetail.fromJson(res.data!);
  });

  Future<AssignmentDetail> update(String id, AssignmentDraft draft) =>
      _call(() async {
        final body = draft.toJson()..remove('class_subject_id');
        final res = await _dio.put<Map<String, Object?>>(
          '/v1/assignments/$id',
          data: body,
        );
        return AssignmentDetail.fromJson(res.data!);
      });

  Future<void> delete(String id) =>
      _call(() => _dio.delete<void>('/v1/assignments/$id'));

  Future<Submission> submit(
    String assignmentId, {
    String? note,
    required List<String> attachmentIds,
  }) => _call(() async {
    final res = await _dio.put<Map<String, Object?>>(
      '/v1/assignments/$assignmentId/submission',
      data: {'note': note, 'attachment_ids': attachmentIds},
    );
    return Submission.fromJson(res.data!);
  });

  Future<List<SubmissionRosterEntry>> submissions(String assignmentId) =>
      _call(() async {
        final res = await _dio.get<List<Object?>>(
          '/v1/assignments/$assignmentId/submissions',
        );
        return [
          for (final e in res.data!)
            SubmissionRosterEntry.fromJson(e! as Map<String, Object?>),
        ];
      });

  Future<Submission> grade(
    String submissionId, {
    required int score,
    String? feedback,
  }) => _call(() async {
    final res = await _dio.put<Map<String, Object?>>(
      '/v1/submissions/$submissionId/grade',
      data: {'score': score, 'feedback': feedback},
    );
    return Submission.fromJson(res.data!);
  });

  Future<UploadTicket> createUpload({
    required AttachmentPurpose purpose,
    required String filename,
    required String contentType,
    required int sizeBytes,
  }) => _call(() async {
    final res = await _dio.post<Map<String, Object?>>(
      '/v1/uploads',
      data: {
        'purpose': purpose.wire,
        'filename': filename,
        'content_type': contentType,
        'size_bytes': sizeBytes,
      },
    );
    return UploadTicket.fromJson(res.data!);
  });

  Future<PresignedRequest> downloadUrl(String attachmentId) => _call(() async {
    final res = await _dio.get<Map<String, Object?>>(
      '/v1/attachments/$attachmentId/download',
    );
    return PresignedRequest.fromJson(res.data!);
  });

  Future<T> _call<T>(Future<T> Function() run) async {
    try {
      return await run();
    } on DioException catch (e) {
      throw AssignmentException(assignmentFailureFrom(e));
    }
  }
}

AssignmentFailure assignmentFailureFrom(DioException e) {
  final status = e.response?.statusCode;
  if (status == null) {
    return switch (e.type) {
      DioExceptionType.connectionError ||
      DioExceptionType.connectionTimeout ||
      DioExceptionType.receiveTimeout ||
      DioExceptionType.sendTimeout => AssignmentFailure.network,
      _ => AssignmentFailure.unknown,
    };
  }
  final data = e.response?.data;
  final type = data is Map ? data['type'] as String? : null;
  final slug = type?.split('/').last;
  return switch ((status, slug)) {
    (_, 'already-graded') => AssignmentFailure.alreadyGraded,
    (_, 'past-due') => AssignmentFailure.pastDue,
    (_, 'has-submissions') => AssignmentFailure.hasSubmissions,
    (_, 'invalid-attachment') => AssignmentFailure.invalidAttachment,
    (_, 'too-many-attachments') => AssignmentFailure.tooManyAttachments,
    (_, 'file-too-large') => AssignmentFailure.fileTooLarge,
    (_, 'unsupported-file-type') => AssignmentFailure.unsupportedFile,
    (_, 'score-out-of-range') => AssignmentFailure.scoreOutOfRange,
    (_, 'score-above-max') => AssignmentFailure.scoreAboveMax,
    (_, 'due-in-past') => AssignmentFailure.dueInPast,
    (_, 'empty-submission') => AssignmentFailure.emptySubmission,
    (_, 'inactive-academic-year') => AssignmentFailure.inactiveYear,
    (_, 'storage-not-configured') => AssignmentFailure.storageUnavailable,
    (400, _) => AssignmentFailure.invalidRequest,
    (403, _) => AssignmentFailure.forbidden,
    (404, _) => AssignmentFailure.notFound,
    _ => AssignmentFailure.unknown,
  };
}
