import 'dart:typed_data';

import 'package:dio/dio.dart';
import 'package:edutracer/features/assignments/data/assignment_models.dart';
import 'package:edutracer/features/assignments/data/assignments_api.dart';
import 'package:edutracer/features/assignments/data/file_transfer.dart';
import 'package:flutter_test/flutter_test.dart';

import '../../support/fake_adapter.dart';
import 'assignment_fixtures.dart';

class _Opener implements UrlOpener {
  final opened = <Uri>[];

  @override
  Future<bool> open(Uri uri) async {
    opened.add(uri);
    return true;
  }
}

void main() {
  late FakeAdapter adapter;
  late AssignmentsApi api;

  void respond(FakeResponder responder) {
    adapter = FakeAdapter(responder);
    api = AssignmentsApi(
      Dio(BaseOptions(baseUrl: 'http://api.test'))..httpClientAdapter = adapter,
    );
  }

  Future<AssignmentFailure> failureOf(Future<Object?> future) async {
    try {
      await future;
    } on AssignmentException catch (e) {
      return e.failure;
    }
    fail('expected AssignmentException');
  }

  test('models parse details, submissions and progress', () {
    final d = AssignmentDetail.fromJson(
      detailJson(mine: submissionJson(graded: true)),
    );
    expect(d.assignment.subjectName, 'Matematika');
    expect(d.assignment.maxScore, 100);
    expect(d.attachments.single.sizeBytes, 1572864);
    expect(formatBytes(d.attachments.single.sizeBytes), '1,5 MB');
    expect(d.mySubmission!.score, 88);
    expect(
      d.mySubmission!.attachments.single.purpose,
      AttachmentPurpose.submission,
    );
    expect(d.canSubmit(DateTime.utc(2026, 12, 18)), isFalse, reason: 'graded');
    expect(d.progress(DateTime.utc(2026, 12, 18)), StudentProgress.graded);

    final open = AssignmentDetail.fromJson(detailJson());
    expect(open.canSubmit(DateTime.utc(2026, 12, 18)), isTrue);
    expect(open.progress(DateTime.utc(2026, 12, 30)), StudentProgress.overdue);
    final strict = AssignmentDetail.fromJson(
      detailJson(assignment: assignmentJson(allowLate: false)),
    );
    expect(strict.canSubmit(DateTime.utc(2026, 12, 30)), isFalse);
    expect(
      AssignmentSummary.fromJson(
        summaryJson(
          mine: {
            'id': 's',
            'status': 'submitted',
            'submitted_at': '2026-12-18T02:00:00Z',
            'is_late': true,
          },
        ),
      ).progress(DateTime.utc(2026, 12, 30)),
      StudentProgress.late,
    );
    expect(contentTypeFor('Esai.DOCX'), startsWith('application/vnd.openxml'));
    expect(contentTypeFor('virus.exe'), isNull);
  });

  test('create posts the draft and update omits the class subject', () async {
    respond(
      (_) async => FakeResponse(201, detailJson(staff: true, manage: true)),
    );
    final draft = AssignmentDraft(
      classSubjectId: 'cs-1',
      title: 'Latihan',
      dueAt: DateTime.utc(2026, 12, 24, 16, 59),
      maxScore: 100,
      allowLate: false,
      attachmentIds: const ['file-1'],
    );
    await api.create(draft);
    await api.update('tugas-1', draft);
    expect(adapter.seen[0].method, 'POST');
    expect(adapter.seen[0].path, '/v1/assignments');
    expect(adapter.seen[0].body, {
      'class_subject_id': 'cs-1',
      'title': 'Latihan',
      'description': null,
      'due_at': '2026-12-24T16:59:00.000Z',
      'max_score': 100,
      'allow_late': false,
      'attachment_ids': ['file-1'],
    });
    expect(adapter.seen[1].method, 'PUT');
    expect(adapter.seen[1].path, '/v1/assignments/tugas-1');
    expect(
      (adapter.seen[1].body! as Map).containsKey('class_subject_id'),
      isFalse,
    );
  });

  test('submit, roster, grade and download use the right endpoints', () async {
    respond(
      (o) async => switch (o.path) {
        '/v1/assignments/tugas-1/submission' => FakeResponse(
          201,
          submissionJson(),
        ),
        '/v1/assignments/tugas-1/submissions' => FakeResponse(200, [
          {
            'student': {'id': 'sari', 'name': 'Sari'},
            'submission': submissionJson(),
          },
          {
            'student': {'id': 'tono', 'name': 'Tono'},
            'submission': null,
          },
        ]),
        '/v1/submissions/sub-1/grade' => FakeResponse(
          200,
          submissionJson(graded: true),
        ),
        _ => const FakeResponse(404),
      },
    );
    final s = await api.submit(
      'tugas-1',
      note: 'x',
      attachmentIds: const ['f'],
    );
    expect(s.status, SubmissionStatus.submitted);
    expect(adapter.seen.last.body, {
      'note': 'x',
      'attachment_ids': ['f'],
    });
    final roster = await api.submissions('tugas-1');
    expect(roster.map((e) => e.submission != null), [true, false]);
    final graded = await api.grade('sub-1', score: 88, feedback: 'Bagus');
    expect(graded.isGraded, isTrue);
    expect(adapter.seen.last.body, {'score': 88, 'feedback': 'Bagus'});
  });

  test('maps problem slugs to failures', () async {
    for (final (status, slug, failure) in [
      (409, 'already-graded', AssignmentFailure.alreadyGraded),
      (409, 'past-due', AssignmentFailure.pastDue),
      (409, 'has-submissions', AssignmentFailure.hasSubmissions),
      (400, 'invalid-attachment', AssignmentFailure.invalidAttachment),
      (400, 'file-too-large', AssignmentFailure.fileTooLarge),
      (400, 'unsupported-file-type', AssignmentFailure.unsupportedFile),
      (400, 'score-out-of-range', AssignmentFailure.scoreOutOfRange),
      (409, 'score-above-max', AssignmentFailure.scoreAboveMax),
      (503, 'storage-not-configured', AssignmentFailure.storageUnavailable),
      (400, 'bad-request', AssignmentFailure.invalidRequest),
      (403, 'insufficient-role', AssignmentFailure.forbidden),
      (404, null, AssignmentFailure.notFound),
    ]) {
      respond(
        (_) async => FakeResponse(status, {
          'type': slug == null
              ? 'about:blank'
              : 'https://edutracer.app/problems/$slug',
          'status': status,
        }),
      );
      expect(await failureOf(api.detail('x')), failure, reason: '$slug');
    }
    respond(
      (o) async => throw DioException.connectionError(
        requestOptions: o,
        reason: 'offline',
      ),
    );
    expect(await failureOf(api.list()), AssignmentFailure.network);
  });

  test(
    'upload asks for a ticket then PUTs bytes to storage without the token',
    () async {
      respond(
        (_) async => FakeResponse(201, {
          'attachment': attachmentJson(),
          'upload': {
            'method': 'PUT',
            'url': 'http://s3.test/edutracer/s/assignment/file-1?X-Amz-Signature=abc',
            'headers': {
              'content-type': 'application/pdf',
              'content-length': '3',
            },
            'expires_at': '2026-12-17T02:00:00Z',
          },
        }),
      );
      api = AssignmentsApi(
        Dio(
          BaseOptions(
            baseUrl: 'http://api.test',
            headers: {'Authorization': 'Bearer secret-token'},
          ),
        )..httpClientAdapter = adapter,
      );
      final storage = FakeAdapter(
        (_) async => const FakeResponse(200, null, 'text/plain'),
      );
      final transfer = FileTransfer(api, Dio()..httpClientAdapter = storage);
      final file = PickedFile(
        name: 'soal.pdf',
        bytes: Uint8List.fromList([1, 2, 3]),
        contentType: 'application/pdf',
      );

      final attachment = await transfer.upload(
        AttachmentPurpose.assignment,
        file,
      );
      expect(attachment.id, 'file-1');
      expect(adapter.seen.single.body, {
        'purpose': 'assignment',
        'filename': 'soal.pdf',
        'content_type': 'application/pdf',
        'size_bytes': 3,
      });
      final put = storage.seen.single;
      expect(put.method, 'PUT');
      expect(
        put.path,
        startsWith('http://s3.test/edutracer/s/assignment/file-1?'),
      );
      expect(put.headers['content-type'], 'application/pdf');
      expect(put.headers['content-length'], '3');
      expect(
        put.headers.keys.map((k) => k.toLowerCase()),
        isNot(contains('authorization')),
      );
    },
  );

  test(
    'failed storage PUT is an upload failure; download opens the URL',
    () async {
      respond(
        (o) async => o.path.endsWith('/download')
            ? const FakeResponse(200, {
                'method': 'GET',
                'url': 'http://s3.test/x?X-Amz-Signature=abc',
                'headers': <String, String>{},
                'expires_at': '2026-12-17T02:00:00Z',
              })
            : FakeResponse(201, {
                'attachment': attachmentJson(),
                'upload': {
                  'method': 'PUT',
                  'url': 'http://s3.test/x',
                  'headers': {'content-type': 'application/pdf'},
                  'expires_at': '2026-12-17T02:00:00Z',
                },
              }),
      );
      final opener = _Opener();
      final transfer = FileTransfer(
        api,
        Dio()
          ..httpClientAdapter = FakeAdapter(
            (_) async => const FakeResponse(403, null, 'application/xml'),
          ),
        opener: opener,
      );
      final file = PickedFile(
        name: 'a.pdf',
        bytes: Uint8List(1),
        contentType: 'application/pdf',
      );
      expect(
        await failureOf(transfer.upload(AttachmentPurpose.assignment, file)),
        AssignmentFailure.uploadFailed,
      );
      await transfer.open(Attachment.fromJson(attachmentJson()));
      expect(
        opener.opened.single.toString(),
        'http://s3.test/x?X-Amz-Signature=abc',
      );
    },
  );
}
