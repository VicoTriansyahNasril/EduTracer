import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../assignments/data/assignment_models.dart' show TeachingItem;
import '../data/grade_models.dart';
import '../data/grades_api.dart';

class GradebookState extends Equatable {
  const GradebookState({
    this.loading = true,
    this.failure,
    this.targets = const [],
    this.terms = const [],
    this.target,
    this.term,
    this.items = const [],
    this.loadingItems = false,
  });

  final bool loading;
  final GradeFailure? failure;
  final List<TeachingItem> targets;
  final List<TermRef> terms;
  final TeachingItem? target;
  final TermRef? term;
  final List<GradeItem> items;
  final bool loadingItems;

  GradebookState copyWith({
    bool? loading,
    GradeFailure? Function()? failure,
    List<TeachingItem>? targets,
    List<TermRef>? terms,
    TeachingItem? Function()? target,
    TermRef? Function()? term,
    List<GradeItem>? items,
    bool? loadingItems,
  }) => GradebookState(
    loading: loading ?? this.loading,
    failure: failure == null ? this.failure : failure(),
    targets: targets ?? this.targets,
    terms: terms ?? this.terms,
    target: target == null ? this.target : target(),
    term: term == null ? this.term : term(),
    items: items ?? this.items,
    loadingItems: loadingItems ?? this.loadingItems,
  );

  @override
  List<Object?> get props => [
    loading,
    failure,
    targets,
    terms,
    target,
    term,
    items,
    loadingItems,
  ];
}

/// The teacher's grade items of one class subject and term.
class GradebookCubit extends Cubit<GradebookState> {
  GradebookCubit(this._api, {DateTime? today})
    : _today = today ?? DateTime.now(),
      super(const GradebookState());

  final GradesApi _api;
  final DateTime _today;

  Future<void> load() async {
    emit(const GradebookState());
    try {
      final (targets, terms) = (
        await _api.myClassSubjects(),
        await _api.activeTerms(),
      );
      emit(
        GradebookState(
          loading: false,
          targets: targets,
          terms: terms,
          target: targets.firstOrNull,
          term: currentTerm(terms, _today),
        ),
      );
      await refresh();
    } on GradeException catch (e) {
      emit(GradebookState(loading: false, failure: e.failure));
    }
  }

  Future<void> selectTarget(TeachingItem target) async {
    emit(state.copyWith(target: () => target, items: const []));
    await refresh();
  }

  Future<void> selectTerm(TermRef term) async {
    emit(state.copyWith(term: () => term, items: const []));
    await refresh();
  }

  /// Reloads the items of the selected class subject and term.
  Future<void> refresh() async {
    final target = state.target;
    final term = state.term;
    if (target == null || term == null) return;
    emit(state.copyWith(loadingItems: true, failure: () => null));
    try {
      final items = await _api.items(target.id, termId: term.id);
      if (state.target != target || state.term != term) return;
      emit(state.copyWith(items: items, loadingItems: false));
    } on GradeException catch (e) {
      emit(state.copyWith(loadingItems: false, failure: () => e.failure));
    }
  }
}
