import 'package:dio/dio.dart';
import 'package:edutracer/features/attendance/data/attendance_api.dart';
import 'package:edutracer/features/attendance/data/attendance_models.dart';
import 'package:flutter_test/flutter_test.dart';

import '../../support/fake_adapter.dart';
import 'attendance_fixtures.dart';

void main() {
  late FakeAdapter adapter;
  late AttendanceApi api;

  void respond(FakeResponder responder) {
    adapter = FakeAdapter(responder);
    api = AttendanceApi(
      Dio(BaseOptions(baseUrl: 'http://api.test'))..httpClientAdapter = adapter,
    );
  }

  Future<AttendanceFailure> failureOf(Future<Object?> future) async {
    try {
      await future;
    } on AttendanceException catch (e) {
      return e.failure;
    }
    fail('expected AttendanceException');
  }

  test('openSession posts the slot and parses the roster', () async {
    respond(
      (_) async => FakeResponse(
        201,
        detailJson(sariRecord: recordJson('sari', status: 'late')),
      ),
    );
    final detail = await api.openSession(
      classSubjectId: 'cs-1',
      scheduleId: 'slot-1',
      method: AttendanceMethod.qr,
    );
    final seen = adapter.seen.single;
    expect(seen.method, 'POST');
    expect(seen.path, '/v1/attendance/sessions');
    expect(seen.body, {
      'class_subject_id': 'cs-1',
      'schedule_id': 'slot-1',
      'method': 'qr',
    });
    expect(detail.session.subjectName, 'Matematika');
    expect(detail.session.isOpen, isTrue);
    expect(detail.roster.first.record!.status, AttendanceStatus.late);
    expect(detail.roster.last.record, isNull);
  });

  test('ad hoc sessions omit schedule_id', () async {
    respond((_) async => FakeResponse(201, detailJson()));
    await api.openSession(
      classSubjectId: 'cs-1',
      method: AttendanceMethod.manual,
    );
    expect(adapter.seen.single.body, {
      'class_subject_id': 'cs-1',
      'method': 'manual',
    });
  });

  test('saveRecords sends wire statuses', () async {
    respond((_) async => FakeResponse(200, detailJson()));
    await api.saveRecords('sesi-1', {
      'sari': AttendanceStatus.excused,
      'tono': AttendanceStatus.absent,
    });
    final seen = adapter.seen.single;
    expect(seen.method, 'PUT');
    expect(seen.path, '/v1/attendance/sessions/sesi-1/records');
    expect(seen.body, {
      'records': [
        {'student_id': 'sari', 'status': 'excused'},
        {'student_id': 'tono', 'status': 'absent'},
      ],
    });
  });

  test('scan, qr token, recap and records parse', () async {
    respond((options) async {
      return switch (options.path) {
        '/v1/attendance/scan' => FakeResponse(201, {
          'created': true,
          'record': recordJson('sari', source: 'qr'),
          'session': sessionJson(method: 'qr', canManage: false),
        }),
        '/v1/attendance/sessions/sesi-1/qr' => const FakeResponse(200, {
          'token': 'abc',
          'expires_at': '2026-12-14T00:01:00Z',
          'refresh_after_secs': 12,
        }),
        '/v1/attendance/me/recap' => const FakeResponse(200, {
          'academic_year_id': 'y',
          'counts': {
            'present': 3,
            'late': 1,
            'sick': 0,
            'excused': 0,
            'absent': 2,
            'total': 6,
          },
        }),
        _ => FakeResponse(200, {
          'items': [
            {
              'record': recordJson('sari'),
              'session_id': 'sesi-1',
              'date': '2026-12-14',
              'class': {'id': 'c', 'name': 'X-1'},
              'subject': {'id': 's', 'code': 'MTK', 'name': 'Matematika'},
            },
          ],
          'next_cursor': null,
        }),
      };
    });
    final scan = await api.scan('abc');
    expect(scan.created, isTrue);
    expect(scan.record.source, RecordSource.qr);
    expect(adapter.seen.last.body, {'token': 'abc'});
    final qr = await api.qrToken('sesi-1');
    expect(qr.refreshAfter, const Duration(seconds: 12));
    final recap = await api.myRecap();
    expect(recap[AttendanceStatus.absent], 2);
    expect(recap.total, 6);
    final page = await api.myRecords();
    expect(page.items.single.subjectName, 'Matematika');
  });

  test('problem slugs map to failures', () async {
    final cases = {
      ('invalid-qr', 400): AttendanceFailure.invalidQr,
      ('not-enrolled', 403): AttendanceFailure.notEnrolled,
      ('session-closed', 409): AttendanceFailure.closed,
      ('session-already-open', 409): AttendanceFailure.alreadyOpen,
      ('insufficient-role', 403): AttendanceFailure.forbidden,
      ('weekday-mismatch', 400): AttendanceFailure.invalidRequest,
    };
    for (final MapEntry(key: (slug, status), :value) in cases.entries) {
      respond((_) async => FakeResponse(status, problem(slug, status)));
      expect(await failureOf(api.scan('x')), value, reason: slug);
    }
    respond((_) async => const FakeResponse(404, null));
    expect(await failureOf(api.session('x')), AttendanceFailure.notFound);
    respond(
      (o) async => throw DioException.connectionError(
        requestOptions: o,
        reason: 'offline',
      ),
    );
    expect(await failureOf(api.myRecap()), AttendanceFailure.network);
  });
}
