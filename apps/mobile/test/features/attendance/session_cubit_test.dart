import 'dart:async';

import 'package:edutracer/core/realtime/realtime_client.dart';
import 'package:edutracer/features/attendance/data/attendance_api.dart';
import 'package:edutracer/features/attendance/data/attendance_models.dart';
import 'package:edutracer/features/attendance/presentation/session_cubit.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

import 'attendance_fixtures.dart';

class _MockApi extends Mock implements AttendanceApi {}

void main() {
  late _MockApi api;

  setUp(() => api = _MockApi());

  SessionDetail detail({
    String method = 'manual',
    String status = 'open',
    Map<String, Object?>? sari,
  }) => SessionDetail.fromJson(
    detailJson(
      session: sessionJson(method: method, status: status),
      sariRecord: sari,
    ),
  );

  test('save sends only changed statuses and clears edits', () async {
    when(() => api.session('sesi-1'))
        .thenAnswer((_) async => detail(sari: recordJson('sari')));
    when(
      () => api.saveRecords('sesi-1', any()),
    ).thenAnswer((_) async => detail(sari: recordJson('sari', status: 'sick')));
    final cubit = SessionCubit(api, 'sesi-1');
    addTearDown(cubit.close);
    await cubit.load();

    cubit.setStatus('sari', AttendanceStatus.present); // unchanged
    expect((cubit.state as SessionLoaded).edits, isEmpty);
    cubit.setStatus('sari', AttendanceStatus.sick);
    await cubit.save();

    verify(() => api.saveRecords('sesi-1', {'sari': AttendanceStatus.sick}))
        .called(1);
    final s = cubit.state as SessionLoaded;
    expect(s.edits, isEmpty);
    expect(s.statusOf(s.detail.roster.first), AttendanceStatus.sick);
  });

  test('mark the rest present only touches students without status', () async {
    when(
      () => api.session('sesi-1'),
    ).thenAnswer((_) async => detail(sari: recordJson('sari', status: 'sick')));
    final cubit = SessionCubit(api, 'sesi-1');
    addTearDown(cubit.close);
    await cubit.load();
    cubit.markUnrecordedPresent();
    expect((cubit.state as SessionLoaded).edits, {
      'tono': AttendanceStatus.present,
    });
  });

  test('closeSession saves pending edits first, then closes', () async {
    when(() => api.session('sesi-1')).thenAnswer((_) async => detail());
    when(() => api.saveRecords('sesi-1', any()))
        .thenAnswer((_) async => detail(sari: recordJson('sari')));
    when(() => api.close('sesi-1'))
        .thenAnswer((_) async => detail(status: 'closed'));
    final cubit = SessionCubit(api, 'sesi-1');
    addTearDown(cubit.close);
    await cubit.load();
    cubit.setStatus('sari', AttendanceStatus.present);
    await cubit.closeSession();

    verifyInOrder([
      () => api.saveRecords('sesi-1', any()),
      () => api.close('sesi-1'),
    ]);
    expect((cubit.state as SessionLoaded).detail.session.isOpen, isFalse);
  });

  test('a failed save keeps edits and reports the error', () async {
    when(() => api.session('sesi-1')).thenAnswer((_) async => detail());
    when(() => api.saveRecords('sesi-1', any()))
        .thenThrow(const AttendanceException(AttendanceFailure.network));
    final cubit = SessionCubit(api, 'sesi-1');
    addTearDown(cubit.close);
    await cubit.load();
    cubit.setStatus('tono', AttendanceStatus.absent);
    await cubit.save();
    final s = cubit.state as SessionLoaded;
    expect(s.error, AttendanceFailure.network);
    expect(s.edits, {'tono': AttendanceStatus.absent});
  });

  test('qr sessions fetch the rotating token', () async {
    when(() => api.session('sesi-1'))
        .thenAnswer((_) async => detail(method: 'qr'));
    when(
      () => api.qrToken('sesi-1'),
    ).thenAnswer((_) async => const QrToken('token-1', Duration(seconds: 30)));
    final cubit = SessionCubit(api, 'sesi-1');
    addTearDown(cubit.close);
    await cubit.load();
    await Future<void>.delayed(Duration.zero);
    expect((cubit.state as SessionLoaded).qr?.token, 'token-1');
  });

  test('realtime events for this session update the roster', () async {
    when(() => api.session('sesi-1')).thenAnswer((_) async => detail());
    final events = StreamController<RealtimeEvent>();
    addTearDown(events.close);
    final cubit = SessionCubit(api, 'sesi-1', events: events.stream);
    addTearDown(cubit.close);
    await cubit.load();

    events
      ..add(
        RealtimeEvent('attendance.recorded', 's1', {
          'session_id': 'other',
          'record': recordJson('tono', status: 'absent'),
        }),
      )
      ..add(
        RealtimeEvent('attendance.recorded', 's1', {
          'session_id': 'sesi-1',
          'record': recordJson('sari', status: 'late', source: 'qr'),
        }),
      );
    await Future<void>.delayed(Duration.zero);

    final roster = (cubit.state as SessionLoaded).detail.roster;
    expect(roster.first.record!.status, AttendanceStatus.late);
    expect(roster.last.record, isNull);
  });

  test('load failure is shown', () async {
    when(() => api.session('sesi-1'))
        .thenThrow(const AttendanceException(AttendanceFailure.notFound));
    final cubit = SessionCubit(api, 'sesi-1');
    addTearDown(cubit.close);
    await cubit.load();
    expect(cubit.state, const SessionFailed(AttendanceFailure.notFound));
  });

  setUpAll(() => registerFallbackValue(<String, AttendanceStatus>{}));
}
