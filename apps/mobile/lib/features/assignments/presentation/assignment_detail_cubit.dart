import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../data/assignment_models.dart';
import '../data/assignments_api.dart';

sealed class AssignmentDetailState extends Equatable {
  const AssignmentDetailState();

  @override
  List<Object?> get props => [];
}

final class DetailLoading extends AssignmentDetailState {
  const DetailLoading();
}

final class DetailFailed extends AssignmentDetailState {
  const DetailFailed(this.failure);

  final AssignmentFailure failure;

  @override
  List<Object?> get props => [failure];
}

final class DetailLoaded extends AssignmentDetailState {
  const DetailLoaded(this.detail, {this.error, this.deleted = false});

  final AssignmentDetail detail;

  /// One-shot error of the last action (shown as a snackbar).
  final AssignmentFailure? error;
  final bool deleted;

  @override
  List<Object?> get props => [detail, error, deleted];
}

class AssignmentDetailCubit extends Cubit<AssignmentDetailState> {
  AssignmentDetailCubit(this._api, this.id, {this.studentId})
    : super(const DetailLoading());

  /// A linked child (parents, read only); null for the caller.
  final String? studentId;

  final AssignmentsApi _api;
  final String id;

  Future<void> load() async {
    if (state is! DetailLoaded) emit(const DetailLoading());
    try {
      emit(DetailLoaded(await _api.detail(id, studentId: studentId)));
    } on AssignmentException catch (e) {
      emit(DetailFailed(e.failure));
    }
  }

  Future<void> delete() async {
    final current = state;
    if (current is! DetailLoaded) return;
    try {
      await _api.delete(id);
      emit(DetailLoaded(current.detail, deleted: true));
    } on AssignmentException catch (e) {
      emit(DetailLoaded(current.detail, error: e.failure));
    }
  }

  void reportError(AssignmentFailure failure) {
    final current = state;
    if (current is DetailLoaded) {
      emit(DetailLoaded(current.detail, error: failure));
    }
  }
}
