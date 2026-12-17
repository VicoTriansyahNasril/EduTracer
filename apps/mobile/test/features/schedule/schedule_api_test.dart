import 'package:dio/dio.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/schedule/data/schedule_api.dart';
import 'package:edutracer/features/schedule/data/schedule_models.dart';
import 'package:flutter_test/flutter_test.dart';

import '../../support/fake_adapter.dart';
import 'schedule_fixtures.dart';

void main() {
  late FakeAdapter adapter;
  late ScheduleApi api;

  void respond(FakeResponder responder) {
    adapter = FakeAdapter(responder);
    final dio = Dio(BaseOptions(baseUrl: 'http://api.test'))
      ..httpClientAdapter = adapter;
    api = ScheduleApi(dio);
  }

  Future<ScheduleFailure> failureOf(Future<Object?> future) async {
    try {
      await future;
    } on ScheduleException catch (e) {
      return e.failure;
    }
    fail('expected ScheduleException');
  }

  test('weekly sends the role and parses slots', () async {
    late RequestOptions seen;
    respond((options) async {
      seen = options;
      return FakeResponse(
        200,
        weeklyJson(
          role: 'student',
          slots: [
            slotJson(),
            slotJson(id: 'slot-2', day: 3, room: null, teacherName: null),
          ],
        ),
      );
    });

    final schedule = await api.weekly(SchoolRole.student);

    expect(seen.path, '/v1/schedule');
    expect(seen.queryParameters, {'as': 'student'});
    expect(schedule.role, SchoolRole.student);
    expect(schedule.academicYearId, 'year-1');
    expect(schedule.slots, hasLength(2));
    final first = schedule.slots.first;
    expect(first.day, Weekday.monday);
    expect(first.timeRange, '07:00–08:30');
    expect(first.className, 'X-1');
    expect(first.subjectName, 'Matematika');
    expect(first.teacherName, 'Rina');
    expect(first.room, 'R-101');
    expect(schedule.slots.last.teacherName, isNull);
    expect(schedule.slots.last.room, isNull);
    expect(schedule.slotsFor(Weekday.wednesday).single.id, 'slot-2');
    expect(schedule.slotsFor(Weekday.tuesday), isEmpty);
  });

  test('no active academic year parses as an empty schedule', () async {
    respond((_) async => FakeResponse(200, weeklyJson(academicYearId: null)));

    final schedule = await api.weekly(SchoolRole.teacher);

    expect(schedule.hasActiveYear, isFalse);
    expect(schedule.slots, isEmpty);
  });

  test('maps errors to failures', () async {
    respond((_) async => FakeResponse(403, problem('insufficient-role', 403)));
    expect(
      await failureOf(api.weekly(SchoolRole.teacher)),
      ScheduleFailure.forbidden,
    );

    respond((_) async => FakeResponse(500, problem('internal', 500)));
    expect(
      await failureOf(api.weekly(SchoolRole.teacher)),
      ScheduleFailure.unknown,
    );

    respond(
      (options) async => throw DioException.connectionError(
        requestOptions: options,
        reason: 'offline',
      ),
    );
    expect(
      await failureOf(api.weekly(SchoolRole.teacher)),
      ScheduleFailure.network,
    );
  });

  test('weekdays have Indonesian labels and ISO numbers', () {
    expect(Weekday.fromIso(1), Weekday.monday);
    expect(Weekday.fromIso(7).label, 'Minggu');
    expect(Weekday.values.map((d) => d.label), [
      'Senin',
      'Selasa',
      'Rabu',
      'Kamis',
      'Jumat',
      'Sabtu',
      'Minggu',
    ]);
  });
}
