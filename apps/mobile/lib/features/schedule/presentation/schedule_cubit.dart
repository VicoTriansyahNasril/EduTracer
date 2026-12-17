import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../auth/data/auth_models.dart';
import '../data/schedule_api.dart';
import '../data/schedule_models.dart';

sealed class ScheduleState extends Equatable {
  const ScheduleState();

  @override
  List<Object?> get props => [];
}

final class ScheduleLoading extends ScheduleState {
  const ScheduleLoading();
}

final class ScheduleLoaded extends ScheduleState {
  const ScheduleLoaded(this.schedule);

  final WeeklySchedule schedule;

  @override
  List<Object?> get props => [schedule];
}

final class ScheduleError extends ScheduleState {
  const ScheduleError(this.failure);

  final ScheduleFailure failure;

  @override
  List<Object?> get props => [failure];
}

/// Loads one role's weekly schedule; a page never mixes roles.
class ScheduleCubit extends Cubit<ScheduleState> {
  ScheduleCubit(this._api, this.role, {this.studentId})
    : super(const ScheduleLoading());

  final ScheduleApi _api;
  final SchoolRole role;

  /// A linked child (parents); null for the caller's own schedule.
  final String? studentId;

  Future<void> load() async {
    emit(const ScheduleLoading());
    try {
      emit(ScheduleLoaded(await _api.weekly(role, studentId: studentId)));
    } on ScheduleException catch (e) {
      emit(ScheduleError(e.failure));
    }
  }
}
