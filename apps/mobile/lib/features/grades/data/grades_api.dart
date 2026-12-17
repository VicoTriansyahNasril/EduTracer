import 'package:dio/dio.dart';

import '../../assignments/data/assignment_models.dart'
    show AssignmentPage, PresignedRequest, TeachingItem;
import '../../assignments/data/file_transfer.dart' show UrlOpener;
import 'grade_models.dart';

enum GradeFailure {
  forbidden,
  notFound,
  termMismatch,
  inactiveYear,
  invalidAssignment,
  assignmentLinked,
  notEnrolled,
  scoreOutOfRange,
  scoreAboveMax,
  notLinked,
  pdfNotReady,
  storageUnavailable,
  invalidRequest,
  network,
  unknown,
}

class GradeException implements Exception {
  const GradeException(this.failure);

  final GradeFailure failure;

  @override
  String toString() => 'GradeException($failure)';
}

/// Indonesian message for a failure, shown in snackbars and error views.
String gradeMessage(GradeFailure failure) => switch (failure) {
  GradeFailure.forbidden => 'Anda tidak berhak melihat atau mengubah ini.',
  GradeFailure.notFound => 'Data tidak ditemukan.',
  GradeFailure.termMismatch =>
    'Semester tidak termasuk tahun ajaran kelas ini.',
  GradeFailure.inactiveYear => 'Tahun ajaran kelas ini tidak aktif.',
  GradeFailure.invalidAssignment => 'Tugas yang dipilih bukan dari mapel ini.',
  GradeFailure.assignmentLinked => 'Tugas ini sudah dipakai item nilai lain.',
  GradeFailure.notEnrolled => 'Ada siswa yang tidak terdaftar di kelas ini.',
  GradeFailure.scoreOutOfRange => 'Nilai harus 0 sampai nilai maksimum.',
  GradeFailure.scoreAboveMax =>
    'Ada nilai yang lebih tinggi dari nilai maksimum.',
  GradeFailure.notLinked => 'Item nilai ini tidak terhubung ke tugas.',
  GradeFailure.pdfNotReady =>
    'Berkas rapot sedang disiapkan. Coba lagi sebentar lagi.',
  GradeFailure.storageUnavailable =>
    'Penyimpanan file belum tersedia. Hubungi admin sekolah.',
  GradeFailure.invalidRequest => 'Periksa kembali isian Anda.',
  GradeFailure.network => 'Tidak dapat terhubung ke server.',
  GradeFailure.unknown => 'Terjadi kesalahan. Coba lagi.',
};

/// Grade item, score, own-grade and report-card endpoints on the
/// authenticated [Dio].
class GradesApi {
  GradesApi(this._dio, {this.opener});

  final Dio _dio;

  /// Opens downloaded report cards; null disables [openReportCard].
  final UrlOpener? opener;

  /// Class subjects the teacher teaches in the active year.
  Future<List<TeachingItem>> myClassSubjects() => _call(() async {
    final res = await _dio.get<List<Object?>>('/v1/me/class-subjects');
    return [
      for (final i in res.data!)
        TeachingItem.fromJson(i! as Map<String, Object?>),
    ];
  });

  /// Terms of the active academic year; empty when none is active.
  Future<List<TermRef>> activeTerms() async {
    try {
      final res = await _dio.get<Map<String, Object?>>(
        '/v1/academic-years/active',
      );
      return [
        for (final t in res.data!['terms']! as List<Object?>)
          TermRef.fromJson(t! as Map<String, Object?>),
      ];
    } on DioException catch (e) {
      if (e.response?.statusCode == 404) return const [];
      throw GradeException(gradeFailureFrom(e));
    }
  }

  Future<List<GradeItem>> items(
    String classSubjectId, {
    String? termId,
  }) => _call(() async {
    final res = await _dio.get<List<Object?>>(
      '/v1/grade-items',
      queryParameters: {'class_subject_id': classSubjectId, 'term_id': ?termId},
    );
    return [
      for (final i in res.data!) GradeItem.fromJson(i! as Map<String, Object?>),
    ];
  });

  /// Assignments of [classSubjectId] a new grade item may import from.
  Future<List<AssignmentOption>> assignmentOptions(String classSubjectId) =>
      _call(() async {
        final res = await _dio.get<Map<String, Object?>>(
          '/v1/assignments',
          queryParameters: {'class_subject_id': classSubjectId, 'limit': 100},
        );
        return [
          for (final s in AssignmentPage.fromJson(res.data!).items)
            AssignmentOption(
              s.assignment.id,
              s.assignment.title,
              s.assignment.maxScore,
            ),
        ];
      });

  Future<GradeItemDetail> detail(String id) => _call(() async {
    final res = await _dio.get<Map<String, Object?>>('/v1/grade-items/$id');
    return GradeItemDetail.fromJson(res.data!);
  });

  Future<GradeItemDetail> create(GradeItemDraft draft) => _call(() async {
    final res = await _dio.post<Map<String, Object?>>(
      '/v1/grade-items',
      data: draft.toCreateJson(),
    );
    return GradeItemDetail.fromJson(res.data!);
  });

  Future<GradeItemDetail> update(String id, GradeItemDraft draft) =>
      _call(() async {
        final res = await _dio.put<Map<String, Object?>>(
          '/v1/grade-items/$id',
          data: draft.toUpdateJson(),
        );
        return GradeItemDetail.fromJson(res.data!);
      });

  Future<void> delete(String id) =>
      _call(() => _dio.delete<void>('/v1/grade-items/$id'));

  /// Saves [scores] by student id; null clears a score.
  Future<GradeItemDetail> saveScores(String id, Map<String, int?> scores) =>
      _call(() async {
        final res = await _dio.put<Map<String, Object?>>(
          '/v1/grade-items/$id/grades',
          data: {
            'grades': [
              for (final e in scores.entries)
                {'student_id': e.key, 'score': e.value},
            ],
          },
        );
        return GradeItemDetail.fromJson(res.data!);
      });

  /// Re-imports scores from the linked assignment.
  Future<GradeItemDetail> sync(String id) => _call(() async {
    final res = await _dio.post<Map<String, Object?>>(
      '/v1/grade-items/$id/sync',
    );
    return GradeItemDetail.fromJson(res.data!);
  });

  /// The caller's grades, or a linked child's ([studentId], parents).
  Future<MyGrades> myGrades({String? termId, String? studentId}) =>
      _call(() async {
        final res = await _dio.get<Map<String, Object?>>(
          '/v1/me/grades',
          queryParameters: {'term_id': ?termId, 'student_id': ?studentId},
        );
        return MyGrades.fromJson(res.data!);
      });

  Future<List<ReportCard>> reportCards({String? studentId}) => _call(() async {
    final res = await _dio.get<List<Object?>>(
      '/v1/report-cards',
      queryParameters: {'student_id': ?studentId},
    );
    return [
      for (final r in res.data!)
        ReportCard.fromJson(r! as Map<String, Object?>),
    ];
  });

  Future<ReportCard> reportCard(String id) => _call(() async {
    final res = await _dio.get<Map<String, Object?>>('/v1/report-cards/$id');
    return ReportCard.fromJson(res.data!);
  });

  Future<PresignedRequest> reportCardDownload(String id) => _call(() async {
    final res = await _dio.get<Map<String, Object?>>(
      '/v1/report-cards/$id/download',
    );
    return PresignedRequest.fromJson(res.data!);
  });

  /// Opens the report card PDF outside the app.
  Future<void> openReportCard(String id) async {
    final get = await reportCardDownload(id);
    final opener = this.opener;
    if (opener == null || !await opener.open(Uri.parse(get.url))) {
      throw const GradeException(GradeFailure.unknown);
    }
  }

  Future<T> _call<T>(Future<T> Function() run) async {
    try {
      return await run();
    } on DioException catch (e) {
      throw GradeException(gradeFailureFrom(e));
    }
  }
}

GradeFailure gradeFailureFrom(DioException e) {
  final status = e.response?.statusCode;
  if (status == null) {
    return switch (e.type) {
      DioExceptionType.connectionError ||
      DioExceptionType.connectionTimeout ||
      DioExceptionType.receiveTimeout ||
      DioExceptionType.sendTimeout => GradeFailure.network,
      _ => GradeFailure.unknown,
    };
  }
  final data = e.response?.data;
  final type = data is Map ? data['type'] as String? : null;
  final slug = type?.split('/').last;
  return switch ((status, slug)) {
    (_, 'term-mismatch') => GradeFailure.termMismatch,
    (_, 'inactive-academic-year') => GradeFailure.inactiveYear,
    (_, 'invalid-assignment') => GradeFailure.invalidAssignment,
    (_, 'assignment-already-linked') => GradeFailure.assignmentLinked,
    (_, 'not-enrolled') => GradeFailure.notEnrolled,
    (_, 'score-out-of-range') => GradeFailure.scoreOutOfRange,
    (_, 'score-above-max') => GradeFailure.scoreAboveMax,
    (_, 'not-linked') => GradeFailure.notLinked,
    (_, 'pdf-not-ready') => GradeFailure.pdfNotReady,
    (_, 'storage-not-configured') => GradeFailure.storageUnavailable,
    (403, _) => GradeFailure.forbidden,
    (404, _) => GradeFailure.notFound,
    (503, _) => GradeFailure.storageUnavailable,
    (400 || 422, _) => GradeFailure.invalidRequest,
    _ => GradeFailure.unknown,
  };
}
