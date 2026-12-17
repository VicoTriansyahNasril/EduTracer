import 'package:bloc_test/bloc_test.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/auth/presentation/auth_cubit.dart';
import 'package:edutracer/features/auth/presentation/login_page.dart';
import 'package:edutracer/features/auth/presentation/school_picker_page.dart';
import 'package:edutracer/features/auth/presentation/splash_page.dart';
import 'package:edutracer/features/system/presentation/health_cubit.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

import '../../support/layout.dart';

class _MockAuth extends MockCubit<AuthState> implements AuthCubit {}

class _MockHealth extends MockCubit<HealthState> implements HealthCubit {}

/// Safe-area and responsive checks of the M1 auth screens on every test
/// device (small, notched, tablet, large text, landscape).
void main() {
  late _MockAuth auth;
  late _MockHealth health;

  setUp(() {
    auth = _MockAuth();
    health = _MockHealth();
    when(() => auth.logout()).thenAnswer((_) async {});
  });

  Future<void> pump(
    WidgetTester tester,
    AuthState state,
    Widget page, {
    HealthState healthState = const HealthOnline('0.1.0'),
  }) async {
    when(() => auth.state).thenReturn(state);
    when(() => health.state).thenReturn(healthState);
    await tester.pumpWidget(
      MultiBlocProvider(
        providers: [
          BlocProvider<AuthCubit>.value(value: auth),
          BlocProvider<HealthCubit>.value(value: health),
        ],
        child: MaterialApp(home: page),
      ),
    );
    await tester.pump();
  }

  final submit = find.widgetWithText(FilledButton, 'Masuk');

  for (final device in devices) {
    group(device.name, () {
      testWidgets('login fits with an error and the server offline', (
        tester,
      ) async {
        useDevice(tester, device);
        await pump(
          tester,
          const Unauthenticated(failure: AuthFailure.noActiveMembership),
          const LoginPage(),
          healthState: const HealthOffline(),
        );
        expectNoOverflow(tester);
        expectInsideSafeArea(tester, find.text('EduTracer'), device);
        await tester.ensureVisible(find.text('Coba lagi'));
        await tester.pump();
        expectInsideSafeArea(tester, find.text('Coba lagi'), device);
        await tester.ensureVisible(submit);
        await tester.pump();
        expectInsideSafeArea(tester, submit, device);
      });

      testWidgets('login scrolls above the keyboard', (tester) async {
        useDevice(tester, device);
        await pump(tester, const Unauthenticated(), const LoginPage());
        final keyboard = device.size.height * 0.45;
        withKeyboard(tester, height: keyboard);
        await tester.showKeyboard(
          find.widgetWithText(TextFormField, 'Kata sandi'),
        );
        await tester.pump();
        expectNoOverflow(tester);
        await tester.ensureVisible(submit);
        await tester.pump();
        expect(
          tester.getRect(submit).bottom,
          lessThanOrEqualTo(device.size.height - keyboard),
          reason: 'submit reachable above the keyboard',
        );
      });

      testWidgets('school picker fits long names', (tester) async {
        useDevice(tester, device);
        await pump(
          tester,
          SchoolSelectionRequired([
            for (var i = 0; i < 12; i++)
              Membership(
                schoolId: 's$i',
                schoolName:
                    'Sekolah Menengah Atas Negeri $i Kota Tangerang Selatan',
                roles: const [
                  SchoolRole.schoolAdmin,
                  SchoolRole.teacher,
                  SchoolRole.parent,
                ],
              ),
          ]),
          const SchoolPickerPage(),
        );
        expectNoOverflow(tester);
        expectInsideSafeArea(tester, find.byType(ListView), device);
        final last = find.textContaining('Negeri 11');
        await tester.scrollUntilVisible(last, 200);
        await tester.pump();
        expectInsideSafeArea(tester, last, device);
      });

      testWidgets('splash fits', (tester) async {
        useDevice(tester, device);
        await pump(tester, const AuthUnknown(), const SplashPage());
        expectNoOverflow(tester);
        expectInsideSafeArea(
          tester,
          find.byType(CircularProgressIndicator),
          device,
        );
      });
    });
  }
}
