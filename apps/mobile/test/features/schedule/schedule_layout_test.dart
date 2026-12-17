import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/schedule/data/schedule_api.dart';
import 'package:edutracer/features/schedule/data/schedule_models.dart';
import 'package:edutracer/features/schedule/presentation/schedule_page.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

import '../../support/layout.dart';
import 'schedule_fixtures.dart';

class _MockApi extends Mock implements ScheduleApi {}

/// Safe-area and responsive checks of the weekly schedule on every test
/// device: a long day, an empty day, no active year and an error.
void main() {
  late _MockApi api;

  setUp(() => api = _MockApi());

  Future<void> pump(WidgetTester tester, SchoolRole role) async {
    await tester.pumpWidget(
      RepositoryProvider<ScheduleApi>.value(
        value: api,
        child: MaterialApp(
          home: SchedulePage(role: role, today: Weekday.monday),
        ),
      ),
    );
    await tester.pumpAndSettle();
  }

  final longDay = [
    for (var i = 0; i < 9; i++)
      slotJson(
        id: 's$i',
        day: 1,
        startsAt: '${(7 + i).toString().padLeft(2, '0')}:00:00',
        endsAt: '${(7 + i).toString().padLeft(2, '0')}:45:00',
        className: 'XII IPA 1',
        subjectName: 'Pendidikan Kewarganegaraan dan Pancasila',
        teacherName: 'Rina Kartika Sari Dewi Lestari',
        room: 'Laboratorium Komputer 2',
      ),
  ];

  for (final device in devices) {
    for (final role in [SchoolRole.teacher, SchoolRole.student]) {
      testWidgets('${role.wire} schedule fits a ${device.name}', (
        tester,
      ) async {
        useDevice(tester, device);
        when(() => api.weekly(role))
            .thenAnswer((_) async => weekly(role, slots: longDay));
        await pump(tester, role);
        expectNoOverflow(tester);
        expectInsideSafeArea(tester, find.byType(TabBar), device);
        final last = find.text('15:00–15:45');
        await tester.scrollUntilVisible(
          last,
          200,
          scrollable: find.byType(Scrollable).last,
        );
        await tester.pump();
        expectInsideSafeArea(tester, last, device);
      });
    }

    testWidgets('empty, no year and error states fit a ${device.name}', (
      tester,
    ) async {
      useDevice(tester, device);
      when(() => api.weekly(SchoolRole.student))
          .thenAnswer((_) async => weekly(SchoolRole.student));
      await pump(tester, SchoolRole.student);
      expectNoOverflow(tester);
      expectInsideSafeArea(tester, find.text('Tidak ada jadwal'), device);

      when(() => api.weekly(SchoolRole.teacher)).thenAnswer(
        (_) async => weekly(SchoolRole.teacher, academicYearId: null),
      );
      await pump(tester, SchoolRole.teacher);
      expectNoOverflow(tester);

      when(() => api.weekly(SchoolRole.teacher))
          .thenThrow(const ScheduleException(ScheduleFailure.network));
      await tester.pumpWidget(const SizedBox());
      await pump(tester, SchoolRole.teacher);
      expectNoOverflow(tester);
      final retry = find.text('Coba lagi');
      await tester.ensureVisible(retry);
      expectInsideSafeArea(tester, retry, device);
    });
  }
}
