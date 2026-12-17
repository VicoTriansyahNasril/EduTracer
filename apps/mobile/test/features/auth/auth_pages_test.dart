import 'package:bloc_test/bloc_test.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/auth/presentation/auth_cubit.dart';
import 'package:edutracer/features/auth/presentation/login_page.dart';
import 'package:edutracer/features/auth/presentation/school_picker_page.dart';
import 'package:edutracer/features/system/presentation/health_cubit.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

class _MockAuth extends MockCubit<AuthState> implements AuthCubit {}

class _MockHealth extends MockCubit<HealthState> implements HealthCubit {}

void main() {
  late _MockAuth auth;
  late _MockHealth health;

  setUp(() {
    auth = _MockAuth();
    health = _MockHealth();
    when(() => health.state).thenReturn(const HealthOnline('0.1.0'));
    when(() => auth.login(any(), any())).thenAnswer((_) async {});
    when(() => auth.selectSchool(any())).thenAnswer((_) async {});
    when(() => auth.logout()).thenAnswer((_) async {});
  });

  Future<void> pump(WidgetTester tester, AuthState state, Widget page) async {
    when(() => auth.state).thenReturn(state);
    await tester.pumpWidget(
      MultiBlocProvider(
        providers: [
          BlocProvider<AuthCubit>.value(value: auth),
          BlocProvider<HealthCubit>.value(value: health),
        ],
        child: MaterialApp(home: page),
      ),
    );
  }

  group('LoginPage', () {
    testWidgets('requires email and password', (tester) async {
      await pump(tester, const Unauthenticated(), const LoginPage());
      await tester.tap(find.widgetWithText(FilledButton, 'Masuk'));
      await tester.pump();

      expect(find.text('Wajib diisi'), findsNWidgets(2));
      verifyNever(() => auth.login(any(), any()));
    });

    testWidgets('submits the credentials', (tester) async {
      await pump(tester, const Unauthenticated(), const LoginPage());
      await tester.enterText(
        find.widgetWithText(TextFormField, 'Email'),
        'rina@example.com',
      );
      await tester.enterText(
        find.widgetWithText(TextFormField, 'Kata sandi'),
        'rahasia',
      );
      await tester.tap(find.widgetWithText(FilledButton, 'Masuk'));
      await tester.pump();

      verify(() => auth.login('rina@example.com', 'rahasia')).called(1);
    });

    final messages = {
      AuthFailure.invalidCredentials: 'Email atau kata sandi salah',
      AuthFailure.accountDisabled: 'Akun Anda dinonaktifkan',
      AuthFailure.noActiveMembership:
          'Anda belum terdaftar aktif di sekolah mana pun',
      AuthFailure.tooManyAttempts: 'Terlalu banyak percobaan, coba lagi nanti',
      AuthFailure.network: 'Tidak dapat terhubung ke server',
    };
    messages.forEach((failure, text) {
      testWidgets('shows "$text" for $failure', (tester) async {
        await pump(
          tester,
          Unauthenticated(failure: failure),
          const LoginPage(),
        );
        expect(find.text(text), findsOneWidget);
      });
    });

    testWidgets('explains an expired session', (tester) async {
      await pump(
        tester,
        const Unauthenticated(sessionExpired: true),
        const LoginPage(),
      );
      expect(
        find.text('Sesi Anda berakhir, silakan masuk lagi'),
        findsOneWidget,
      );
    });

    testWidgets('disables the button while submitting', (tester) async {
      await pump(
        tester,
        const Unauthenticated(submitting: true),
        const LoginPage(),
      );
      final button = tester.widget<FilledButton>(find.byType(FilledButton));
      expect(button.onPressed, isNull);
    });

    testWidgets('shows the server status', (tester) async {
      await pump(tester, const Unauthenticated(), const LoginPage());
      expect(find.text('Server terhubung (v0.1.0)'), findsOneWidget);
    });
  });

  group('SchoolPickerPage', () {
    const memberships = [
      Membership(
        schoolId: 's1',
        schoolName: 'SMA Satu',
        roles: [SchoolRole.teacher],
      ),
      Membership(
        schoolId: 's2',
        schoolName: 'SMP Dua',
        roles: [SchoolRole.parent, SchoolRole.teacher],
      ),
    ];

    testWidgets('lists schools with roles and selects one', (tester) async {
      await pump(
        tester,
        const SchoolSelectionRequired(memberships),
        const SchoolPickerPage(),
      );

      expect(find.text('Pilih sekolah'), findsOneWidget);
      expect(find.text('SMA Satu'), findsOneWidget);
      expect(find.text('Guru, Orang Tua'), findsOneWidget);

      await tester.tap(find.text('SMP Dua'));
      verify(() => auth.selectSchool('s2')).called(1);
    });

    testWidgets('can sign out', (tester) async {
      await pump(
        tester,
        const SchoolSelectionRequired(memberships),
        const SchoolPickerPage(),
      );
      await tester.tap(find.byTooltip('Keluar'));
      verify(() => auth.logout()).called(1);
    });
  });
}
