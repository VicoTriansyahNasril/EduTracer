import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../data/grade_models.dart';
import '../data/grades_api.dart';

sealed class GradeEntryState extends Equatable {
  const GradeEntryState();

  @override
  List<Object?> get props => [];
}

final class GradeEntryLoading extends GradeEntryState {
  const GradeEntryLoading();
}

final class GradeEntryFailed extends GradeEntryState {
  const GradeEntryFailed(this.failure);

  final GradeFailure failure;

  @override
  List<Object?> get props => [failure];
}

final class GradeEntryLoaded extends GradeEntryState {
  const GradeEntryLoaded(this.detail, {this.busy = false, this.revision = 0});

  final GradeItemDetail detail;

  /// Saving, syncing or deleting.
  final bool busy;

  /// Bumped whenever scores come from the server, so fields reset.
  final int revision;

  @override
  List<Object?> get props => [detail, busy, revision];
}

/// One grade item with its roster; saves changed scores in one request.
class GradeEntryCubit extends Cubit<GradeEntryState> {
  GradeEntryCubit(this._api, this.id) : super(const GradeEntryLoading());

  final GradesApi _api;
  final String id;
  int _revision = 0;

  Future<void> load() async {
    emit(const GradeEntryLoading());
    try {
      emit(GradeEntryLoaded(await _api.detail(id), revision: ++_revision));
    } on GradeException catch (e) {
      emit(GradeEntryFailed(e.failure));
    }
  }

  /// Scores that differ from the roster; throws [GradeException].
  Future<void> save(Map<String, int?> scores) =>
      _busy(() => _api.saveScores(id, scores));

  /// Re-imports from the linked assignment; throws [GradeException].
  Future<void> sync() => _busy(() => _api.sync(id));

  /// Deletes the item; throws [GradeException].
  Future<void> delete() async {
    final current = state;
    if (current is! GradeEntryLoaded) return;
    emit(GradeEntryLoaded(current.detail, busy: true, revision: _revision));
    try {
      await _api.delete(id);
    } on GradeException {
      emit(GradeEntryLoaded(current.detail, revision: _revision));
      rethrow;
    }
  }

  Future<void> _busy(Future<GradeItemDetail> Function() run) async {
    final current = state;
    if (current is! GradeEntryLoaded || current.busy) return;
    emit(GradeEntryLoaded(current.detail, busy: true, revision: _revision));
    try {
      emit(GradeEntryLoaded(await run(), revision: ++_revision));
    } on GradeException {
      emit(GradeEntryLoaded(current.detail, revision: _revision));
      rethrow;
    }
  }
}
