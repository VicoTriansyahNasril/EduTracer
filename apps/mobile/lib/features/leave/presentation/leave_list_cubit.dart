import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../data/leave_api.dart';
import '../data/leave_models.dart';

sealed class LeaveListState extends Equatable {
  const LeaveListState(this.status);

  /// Filter; null = every status.
  final LeaveStatus? status;

  @override
  List<Object?> get props => [status];
}

final class LeaveListLoading extends LeaveListState {
  const LeaveListLoading(super.status);
}

final class LeaveListFailed extends LeaveListState {
  const LeaveListFailed(super.status, this.failure);

  final LeaveFailure failure;

  @override
  List<Object?> get props => [status, failure];
}

final class LeaveListLoaded extends LeaveListState {
  const LeaveListLoaded(
    super.status,
    this.items, {
    this.nextCursor,
    this.loadingMore = false,
  });

  final List<LeaveRequest> items;
  final String? nextCursor;
  final bool loadingMore;

  @override
  List<Object?> get props => [status, items, nextCursor, loadingMore];
}

/// Leave requests the user may see (or one child's), newest first.
class LeaveListCubit extends Cubit<LeaveListState> {
  LeaveListCubit(this._api, {this.studentId})
    : super(const LeaveListLoading(null));

  final LeaveApi _api;
  final String? studentId;

  Future<void> load({LeaveStatus? status, bool keepFilter = true}) async {
    final filter = keepFilter && status == null ? state.status : status;
    emit(LeaveListLoading(filter));
    try {
      final page = await _api.list(status: filter, studentId: studentId);
      emit(LeaveListLoaded(filter, page.items, nextCursor: page.nextCursor));
    } on LeaveException catch (e) {
      emit(LeaveListFailed(filter, e.failure));
    }
  }

  Future<void> filter(LeaveStatus? status) =>
      load(status: status, keepFilter: false);

  Future<void> loadMore() async {
    final current = state;
    if (current is! LeaveListLoaded ||
        current.nextCursor == null ||
        current.loadingMore) {
      return;
    }
    emit(
      LeaveListLoaded(
        current.status,
        current.items,
        nextCursor: current.nextCursor,
        loadingMore: true,
      ),
    );
    try {
      final page = await _api.list(
        status: current.status,
        studentId: studentId,
        cursor: current.nextCursor,
      );
      emit(
        LeaveListLoaded(current.status, [
          ...current.items,
          ...page.items,
        ], nextCursor: page.nextCursor),
      );
    } on LeaveException {
      emit(
        LeaveListLoaded(
          current.status,
          current.items,
          nextCursor: current.nextCursor,
        ),
      );
    }
  }
}
