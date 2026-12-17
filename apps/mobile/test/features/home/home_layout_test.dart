import 'package:bloc_test/bloc_test.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/auth/presentation/auth_cubit.dart';
import 'package:edutracer/features/guardians/data/guardian_models.dart';
import 'package:edutracer/features/guardians/data/guardians_api.dart';
import 'package:edutracer/features/home/presentation/home_page.dart';
import 'package:edutracer/features/notifications/presentation/notifications_cubit.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

import '../../support/layout.dart';

class _MockAuth extends MockCubit<AuthState> implements AuthCubit {}

class _MockNotifications extends MockCubit<NotificationsState>
    implements NotificationsCubit {}

class _MockGuardians extends Mock implements GuardiansApi {}

Me _me(List<SchoolRole> roles) => Me(
  id: 'u1',
  name: 'Rina Kartika Sari Dewi Lestari',
  email: 'rina@example.com',
  phone: null,
  activeSchoolId: 's1',
  roles: roles,
  memberships: [
    Membership(
      schoolId: 's1',
      schoolName: 'SMA Negeri 1 Kota Tangerang Selatan',
      roles: roles,
    ),
  ],
);

const children = [
  Child(
    id: 'c1',
    name: 'Anak Pertama Dengan Nama Yang Sangat Panjang Sekali',
    relationship: Relationship.mother,
    className: 'XII IPA 1',
  ),
  Child(id: 'c2', name: 'Budi', relationship: Relationship.mother),
  Child(id: 'c3', name: 'Citra', relationship: Relationship.mother),
];

/// Safe-area and responsive checks of the role homes on every test device.
void main() {
  late _MockAuth auth;
  late _MockNotifications notifications;
  late _MockGuardians guardians;

  setUp(() {
    auth = _MockAuth();
    notifications = _MockNotifications();
    guardians = _MockGuardians();
    when(() => guardians.children()).thenAnswer((_) async => children);
    when(() => notifications.state)
        .thenReturn(const NotificationsState(unreadCount: 120));
  });

  Future<void> pump(WidgetTester tester, Me me) async {
    when(() => auth.state).thenReturn(Authenticated(me));
    await tester.pumpWidget(
      RepositoryProvider<GuardiansApi>.value(
        value: guardians,
        child: MultiBlocProvider(
          providers: [
            BlocProvider<AuthCubit>.value(value: auth),
            BlocProvider<NotificationsCubit>.value(value: notifications),
          ],
          child: const MaterialApp(home: HomePage()),
        ),
      ),
    );
  }

  final cases = {
    'teacher': [SchoolRole.teacher],
    'student': [SchoolRole.student],
    'parent': [SchoolRole.parent],
    'school admin': [SchoolRole.schoolAdmin],
    'all four roles': [
      SchoolRole.schoolAdmin,
      SchoolRole.teacher,
      SchoolRole.student,
      SchoolRole.parent,
    ],
  };

  for (final device in devices) {
    cases.forEach((label, roles) {
      testWidgets('$label home fits a ${device.name}', (tester) async {
        useDevice(tester, device);
        await pump(tester, _me(roles));
        await tester.pumpAndSettle();
        expectNoOverflow(tester);
        // The last action can be scrolled into the safe area.
        final buttons = find.byWidgetPredicate((w) => w is ButtonStyleButton);
        if (buttons.evaluate().isNotEmpty) {
          final last = buttons.last;
          await tester.ensureVisible(last);
          await tester.pump();
          expectAboveHomeIndicator(tester, last, device);
          expectInsideSafeArea(tester, last, device);
        }
      });
    });
  }

  testWidgets('roles can be switched on the smallest phone at large text', (
    tester,
  ) async {
    useDevice(
      tester,
      const TestDevice('tiny large text', Size(320, 568), textScale: 2.0),
    );
    await pump(tester, _me(cases['all four roles']!));
    expectNoOverflow(tester);
    await tester.ensureVisible(find.text('Orang Tua'));
    await tester.tap(find.text('Orang Tua'));
    await tester.pump();
    expect(find.text('Beranda Orang Tua'), findsOneWidget);
    expectNoOverflow(tester);
  });
}
