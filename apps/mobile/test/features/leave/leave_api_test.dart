import 'package:dio/dio.dart';
import 'package:edutracer/features/leave/data/leave_api.dart';
import 'package:edutracer/features/leave/data/leave_models.dart';
import 'package:flutter_test/flutter_test.dart';

import '../../support/fake_adapter.dart';
import 'leave_fixtures.dart';

void main() {
  late FakeAdapter adapter;
  late LeaveApi api;
  late RequestOptions last;

  void respond(FakeResponse res) {
    adapter = FakeAdapter((o) async {
      last = o;
      return res;
    });
    api = LeaveApi(
      Dio(BaseOptions(baseUrl: 'http://api.test'))..httpClientAdapter = adapter,
    );
  }

  Future<LeaveFailure> failureOf(Future<Object?> future) async {
    try {
      await future;
    } on LeaveException catch (e) {
      return e.failure;
    }
    fail('expected LeaveException');
  }

  test('list sends filters and parses requests', () async {
    respond(
      FakeResponse(200, {
        'items': [leaveJson(canReview: true)],
        'next_cursor': 'l0',
      }),
    );
    final page = await api.list(status: LeaveStatus.pending, studentId: 'st1');
    expect(last.path, '/v1/leave-requests');
    expect(last.queryParameters, {'status': 'pending', 'student_id': 'st1'});
    final r = page.items.single;
    expect(r.kind, LeaveKind.sick);
    expect(r.days, 2);
    expect(r.className, 'X-1');
    expect(r.requestedBy, 'Ibu Sari');
    expect(r.canReview, isTrue);
    expect(r.range, 'Senin, 14 Des 2026 – Selasa, 15 Des 2026');
    expect(page.nextCursor, 'l0');
  });

  test('create sends dates and attachments', () async {
    respond(FakeResponse(201, leaveDetailJson()));
    final d = await api.create(
      LeaveDraft(
        studentId: 'st1',
        kind: LeaveKind.excused,
        startsOn: DateTime(2026, 12, 3),
        endsOn: DateTime(2026, 12, 4),
        reason: '  Acara keluarga ',
        attachmentIds: const ['f1'],
      ),
    );
    expect(last.data, {
      'student_id': 'st1',
      'kind': 'excused',
      'starts_on': '2026-12-03',
      'ends_on': '2026-12-04',
      'reason': 'Acara keluarga',
      'attachment_ids': ['f1'],
    });
    expect(d.attachments.single.filename, 'Surat dokter 0.pdf');
  });

  test('review and cancel post to their endpoints', () async {
    respond(FakeResponse(200, leaveDetailJson()));
    await api.review('l1', approve: true, note: ' ok ');
    expect(last.path, '/v1/leave-requests/l1/review');
    expect(last.data, {'decision': 'approved', 'note': 'ok'});
    await api.review('l1', approve: false, note: '  ');
    expect(last.data, {'decision': 'rejected'});
    await api.cancel('l1');
    expect(last.path, '/v1/leave-requests/l1/cancel');
  });

  test('problems map to failures', () async {
    for (final (slug, status, failure) in [
      ('not-pending', 409, LeaveFailure.notPending),
      ('range-too-long', 400, LeaveFailure.rangeTooLong),
      ('too-far-in-past', 400, LeaveFailure.tooFarInPast),
      ('invalid-date-range', 400, LeaveFailure.invalidRange),
      ('too-many-attachments', 400, LeaveFailure.tooManyAttachments),
      ('not-requester', 403, LeaveFailure.forbidden),
    ]) {
      respond(FakeResponse(status, problem(slug, status)));
      expect(await failureOf(api.cancel('l1')), failure, reason: slug);
    }
    respond(const FakeResponse(404));
    expect(await failureOf(api.detail('x')), LeaveFailure.notFound);
  });
}
