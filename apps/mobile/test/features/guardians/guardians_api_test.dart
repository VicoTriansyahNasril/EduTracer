import 'package:dio/dio.dart';
import 'package:edutracer/features/assignments/data/assignments_api.dart';
import 'package:edutracer/features/attendance/data/attendance_api.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/grades/data/grades_api.dart';
import 'package:edutracer/features/guardians/data/guardian_models.dart';
import 'package:edutracer/features/guardians/data/guardians_api.dart';
import 'package:edutracer/features/schedule/data/schedule_api.dart';
import 'package:flutter_test/flutter_test.dart';

import '../../support/fake_adapter.dart';

Map<String, Object?> childJson({String id = 'c1', String? className = 'X-1'}) =>
    {
      'id': id,
      'name': 'Sari',
      'relationship': 'mother',
      'class': className == null ? null : {'id': 'k1', 'name': className},
    };

void main() {
  late FakeAdapter adapter;
  late Dio dio;

  void respond(FakeResponder responder) {
    adapter = FakeAdapter(responder);
    dio = Dio(BaseOptions(baseUrl: 'http://api.test'))
      ..httpClientAdapter = adapter;
  }

  Future<GuardianFailure> failureOf(Future<Object?> future) async {
    try {
      await future;
    } on GuardianException catch (e) {
      return e.failure;
    }
    fail('expected GuardianException');
  }

  test('children are parsed with relationship and class', () async {
    respond(
      (_) async => FakeResponse(200, [
        childJson(),
        childJson(id: 'c2', className: null),
      ]),
    );
    final children = await GuardiansApi(dio).children();
    expect(adapter.seen.single.path, '/v1/me/children');
    expect(children.first.relationship, Relationship.mother);
    expect(children.first.className, 'X-1');
    expect(children.last.className, isNull);
  });

  test('link posts the trimmed code and maps failures', () async {
    respond((_) async => FakeResponse(201, childJson()));
    final child = await GuardiansApi(dio).link('  abcd-2345 ');
    expect(adapter.seen.single.body, {'code': 'abcd-2345'});
    expect(child.name, 'Sari');

    respond(
      (_) async => FakeResponse(400, problem('invalid-invite-code', 400)),
    );
    expect(
      await failureOf(GuardiansApi(dio).link('x')),
      GuardianFailure.invalidCode,
    );
    respond((_) async => FakeResponse(429, problem('too-many-requests', 429)));
    expect(
      await failureOf(GuardiansApi(dio).link('x')),
      GuardianFailure.tooManyAttempts,
    );
    respond((_) async => FakeResponse(403, problem('insufficient-role', 403)));
    expect(
      await failureOf(GuardiansApi(dio).link('x')),
      GuardianFailure.forbidden,
    );
  });

  test('student endpoints send student_id only for a child', () async {
    final seen = <String>[];
    respond((options) async {
      final path = options.path;
      seen.add('$path ${options.queryParameters['student_id']}');
      return switch (path) {
        '/v1/schedule' => const FakeResponse(200, {
          'role': 'student',
          'academic_year': null,
          'slots': <Object?>[],
        }),
        '/v1/attendance/me/recap' => const FakeResponse(200, {
          'counts': {
            'present': 0,
            'late': 0,
            'sick': 0,
            'excused': 0,
            'absent': 0,
          },
        }),
        '/v1/report-cards' => const FakeResponse(200, <Object?>[]),
        _ => const FakeResponse(500),
      };
    });
    await ScheduleApi(dio).weekly(SchoolRole.student, studentId: 'c1');
    await ScheduleApi(dio).weekly(SchoolRole.student);
    await AttendanceApi(dio).myRecap(studentId: 'c1');
    await GradesApi(dio).reportCards(studentId: 'c1');
    await GradesApi(dio).reportCards();
    // Endpoints whose fixtures live elsewhere: only the request matters.
    await expectLater(
      AssignmentsApi(dio).list(studentId: 'c1'),
      throwsA(isA<AssignmentException>()),
    );
    await expectLater(
      AssignmentsApi(dio).detail('a1', studentId: 'c1'),
      throwsA(isA<AssignmentException>()),
    );
    await expectLater(
      AttendanceApi(dio).myRecords(studentId: 'c1'),
      throwsA(isA<AttendanceException>()),
    );
    await expectLater(
      GradesApi(dio).myGrades(studentId: 'c1'),
      throwsA(isA<GradeException>()),
    );
    expect(seen, [
      '/v1/schedule c1',
      '/v1/schedule null',
      '/v1/attendance/me/recap c1',
      '/v1/report-cards c1',
      '/v1/report-cards null',
      '/v1/assignments c1',
      '/v1/assignments/a1 c1',
      '/v1/attendance/me/records c1',
      '/v1/me/grades c1',
    ]);
  });
}
