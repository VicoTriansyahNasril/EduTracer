import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/schedule/data/schedule_api.dart';
import 'package:edutracer/features/schedule/data/schedule_models.dart';
import 'package:edutracer/features/schedule/presentation/schedule_page.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

import 'schedule_fixtures.dart';

class _MockApi extends Mock implements ScheduleApi {}

void main() {
  late _MockApi api;

  setUpAll(() => registerFallbackValue(SchoolRole.teacher));
  setUp(() => api = _MockApi());

  Future<void> pump(
    WidgetTester tester,
    SchoolRole role, {
    Weekday today = Weekday.monday,
  }) async {
    await tester.pumpWidget(
      RepositoryProvider<ScheduleApi>.value(
        value: api,
        child: MaterialApp(
          home: SchedulePage(role: role, today: today),
        ),
      ),
    );
    await tester.pumpAndSettle();
  }

  final slots = [
    slotJson(id: 'a', day: 1, className: 'X-1', teacherName: 'Rina'),
    slotJson(
      id: 'b',
      day: 1,
      startsAt: '08:30:00',
      endsAt: '10:00:00',
      className: 'X-1',
      subjectName: 'Fisika',
      teacherName: 'Budi',
      room: null,
    ),
    slotJson(id: 'c', day: 2, className: 'X-2', subjectName: 'Kimia'),
  ];

  testWidgets('teacher view shows the class of each slot, grouped by day', (
    tester,
  ) async {
    when(() => api.weekly(SchoolRole.teacher))
        .thenAnswer((_) async => weekly(SchoolRole.teacher, slots: slots));

    await pump(tester, SchoolRole.teacher);

    expect(find.text('Jadwal Mengajar'), findsOneWidget);
    for (final day in ['Senin', 'Selasa', 'Rabu', 'Kamis', 'Jumat', 'Sabtu']) {
      expect(find.text(day), findsOneWidget);
    }
    expect(find.text('Minggu'), findsNothing);
    expect(find.text('Matematika'), findsOneWidget);
    expect(find.text('Fisika'), findsOneWidget);
    expect(find.text('07:00–08:30'), findsOneWidget);
    expect(find.textContaining('Kelas X-1'), findsNWidgets(2));
    expect(find.textContaining('Rina'), findsNothing);
    expect(find.text('Kimia'), findsNothing);

    await tester.tap(find.text('Selasa'));
    await tester.pumpAndSettle();
    expect(find.text('Kimia'), findsOneWidget);
    expect(find.textContaining('Kelas X-2'), findsOneWidget);
  });

  testWidgets('student view shows the teacher and opens on today', (
    tester,
  ) async {
    when(() => api.weekly(SchoolRole.student))
        .thenAnswer((_) async => weekly(SchoolRole.student, slots: slots));

    await pump(tester, SchoolRole.student, today: Weekday.tuesday);

    expect(find.text('Jadwal Pelajaran'), findsOneWidget);
    expect(find.text('Kimia'), findsOneWidget);
    expect(find.textContaining('Rina'), findsOneWidget);
    expect(find.textContaining('Kelas'), findsNothing);
  });

  testWidgets('shows Sunday only when it has slots', (tester) async {
    when(() => api.weekly(SchoolRole.student)).thenAnswer(
      (_) async => weekly(
        SchoolRole.student,
        slots: [slotJson(day: 7, subjectName: 'Pramuka')],
      ),
    );

    await pump(tester, SchoolRole.student, today: Weekday.sunday);

    expect(find.text('Minggu'), findsOneWidget);
    expect(find.text('Pramuka'), findsOneWidget);
  });

  testWidgets('empty day says there is no schedule', (tester) async {
    when(() => api.weekly(SchoolRole.teacher))
        .thenAnswer((_) async => weekly(SchoolRole.teacher, slots: slots));

    await pump(tester, SchoolRole.teacher, today: Weekday.friday);

    expect(find.text('Tidak ada jadwal'), findsOneWidget);
  });

  testWidgets('explains a missing active academic year', (tester) async {
    when(
      () => api.weekly(SchoolRole.teacher),
    ).thenAnswer((_) async => weekly(SchoolRole.teacher, academicYearId: null));

    await pump(tester, SchoolRole.teacher);

    expect(find.text('Belum ada tahun ajaran aktif'), findsOneWidget);
    expect(find.byType(TabBar), findsNothing);
  });

  testWidgets('retries after an error', (tester) async {
    var calls = 0;
    when(() => api.weekly(SchoolRole.teacher)).thenAnswer((_) async {
      calls++;
      if (calls == 1) throw const ScheduleException(ScheduleFailure.network);
      return weekly(SchoolRole.teacher, slots: slots);
    });

    await pump(tester, SchoolRole.teacher);
    expect(find.text('Tidak dapat terhubung ke server.'), findsOneWidget);

    await tester.tap(find.text('Coba lagi'));
    await tester.pumpAndSettle();

    expect(find.text('Matematika'), findsOneWidget);
    expect(calls, 2);
  });
}
