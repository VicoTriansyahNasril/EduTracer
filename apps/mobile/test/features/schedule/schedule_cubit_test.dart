import 'package:bloc_test/bloc_test.dart';
import 'package:edutracer/features/auth/data/auth_models.dart';
import 'package:edutracer/features/schedule/data/schedule_api.dart';
import 'package:edutracer/features/schedule/presentation/schedule_cubit.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:mocktail/mocktail.dart';

import 'schedule_fixtures.dart';

class _MockApi extends Mock implements ScheduleApi {}

void main() {
  late _MockApi api;
  final schedule = weekly(SchoolRole.teacher, slots: [slotJson()]);

  setUpAll(() => registerFallbackValue(SchoolRole.teacher));
  setUp(() => api = _MockApi());

  blocTest<ScheduleCubit, ScheduleState>(
    'loads the schedule for its role',
    setUp: () =>
        when(() => api.weekly(SchoolRole.teacher))
            .thenAnswer((_) async => schedule),
    build: () => ScheduleCubit(api, SchoolRole.teacher),
    act: (cubit) => cubit.load(),
    expect: () => [const ScheduleLoading(), ScheduleLoaded(schedule)],
    verify: (_) => verify(() => api.weekly(SchoolRole.teacher)).called(1),
  );

  blocTest<ScheduleCubit, ScheduleState>(
    'emits the failure when loading fails',
    setUp: () =>
        when(() => api.weekly(any()))
            .thenThrow(const ScheduleException(ScheduleFailure.network)),
    build: () => ScheduleCubit(api, SchoolRole.student),
    act: (cubit) => cubit.load(),
    expect: () => const [
      ScheduleLoading(),
      ScheduleError(ScheduleFailure.network),
    ],
  );
}
