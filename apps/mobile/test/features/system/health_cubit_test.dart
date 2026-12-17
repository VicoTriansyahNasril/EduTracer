import 'package:bloc_test/bloc_test.dart';
import 'package:edutracer/features/system/data/health_repository.dart';
import 'package:edutracer/features/system/presentation/health_cubit.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

class _MockRepo extends Mock implements HealthRepository {}

void main() {
  late _MockRepo repo;

  setUp(() => repo = _MockRepo());

  blocTest<HealthCubit, HealthState>(
    'emits online when the API reports ok',
    setUp: () => when(
      () => repo.check(),
    ).thenAnswer((_) async => const ApiHealth(status: 'ok', version: '0.1.0')),
    build: () => HealthCubit(repo),
    act: (cubit) => cubit.check(),
    expect: () => const [HealthChecking(), HealthOnline('0.1.0')],
  );

  blocTest<HealthCubit, HealthState>(
    'emits offline when the request fails',
    setUp: () => when(() => repo.check()).thenThrow(Exception('down')),
    build: () => HealthCubit(repo),
    act: (cubit) => cubit.check(),
    expect: () => const [HealthChecking(), HealthOffline()],
  );
}
