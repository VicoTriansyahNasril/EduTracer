import 'package:bloc_test/bloc_test.dart';
import 'package:edutracer/features/system/presentation/health_cubit.dart';
import 'package:edutracer/features/system/presentation/home_page.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:flutter_test/flutter_test.dart';

class _MockCubit extends MockCubit<HealthState> implements HealthCubit {}

void main() {
  Future<void> pump(WidgetTester tester, HealthState state) async {
    final cubit = _MockCubit();
    whenListen(cubit, const Stream<HealthState>.empty(), initialState: state);
    await tester.pumpWidget(
      MaterialApp(
        home: BlocProvider<HealthCubit>.value(
          value: cubit,
          child: const HomePage(),
        ),
      ),
    );
  }

  testWidgets('shows the connected state', (tester) async {
    await pump(tester, const HealthOnline('0.1.0'));
    expect(find.text('Server terhubung (v0.1.0)'), findsOneWidget);
  });

  testWidgets('offers a retry when offline', (tester) async {
    await pump(tester, const HealthOffline());
    expect(find.text('Coba lagi'), findsOneWidget);
  });
}
