import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../data/assignment_models.dart';
import '../data/assignments_api.dart';

sealed class AssignmentsState extends Equatable {
  const AssignmentsState();

  @override
  List<Object?> get props => [];
}

final class AssignmentsLoading extends AssignmentsState {
  const AssignmentsLoading();
}

final class AssignmentsFailed extends AssignmentsState {
  const AssignmentsFailed(this.failure);

  final AssignmentFailure failure;

  @override
  List<Object?> get props => [failure];
}

final class AssignmentsLoaded extends AssignmentsState {
  const AssignmentsLoaded(
    this.items, {
    this.nextCursor,
    this.loadingMore = false,
  });

  final List<AssignmentSummary> items;
  final String? nextCursor;
  final bool loadingMore;

  @override
  List<Object?> get props => [items, nextCursor, loadingMore];
}

/// Assignments the user may see, newest first, with paging.
class AssignmentsCubit extends Cubit<AssignmentsState> {
  AssignmentsCubit(this._api, {this.studentId})
    : super(const AssignmentsLoading());

  final AssignmentsApi _api;

  /// A linked child (parents); null for the caller.
  final String? studentId;

  Future<void> load() async {
    emit(const AssignmentsLoading());
    try {
      final page = await _api.list(studentId: studentId);
      emit(AssignmentsLoaded(page.items, nextCursor: page.nextCursor));
    } on AssignmentException catch (e) {
      emit(AssignmentsFailed(e.failure));
    }
  }

  Future<void> loadMore() async {
    final current = state;
    if (current is! AssignmentsLoaded ||
        current.nextCursor == null ||
        current.loadingMore) {
      return;
    }
    emit(
      AssignmentsLoaded(
        current.items,
        nextCursor: current.nextCursor,
        loadingMore: true,
      ),
    );
    try {
      final page = await _api.list(
        cursor: current.nextCursor,
        studentId: studentId,
      );
      emit(
        AssignmentsLoaded([
          ...current.items,
          ...page.items,
        ], nextCursor: page.nextCursor),
      );
    } on AssignmentException {
      emit(AssignmentsLoaded(current.items, nextCursor: current.nextCursor));
    }
  }
}
