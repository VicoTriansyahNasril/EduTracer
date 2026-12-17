import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../data/guardian_models.dart';
import '../data/guardians_api.dart';

sealed class ChildrenState extends Equatable {
  const ChildrenState();

  @override
  List<Object?> get props => [];
}

final class ChildrenLoading extends ChildrenState {
  const ChildrenLoading();
}

final class ChildrenFailed extends ChildrenState {
  const ChildrenFailed(this.failure);

  final GuardianFailure failure;

  @override
  List<Object?> get props => [failure];
}

final class ChildrenLoaded extends ChildrenState {
  const ChildrenLoaded(this.children, {this.selectedId});

  final List<Child> children;

  /// The child whose shortcuts are shown (first one by default).
  final String? selectedId;

  Child? get selected =>
      children.where((c) => c.id == selectedId).firstOrNull ??
      children.firstOrNull;

  @override
  List<Object?> get props => [children, selectedId];
}

/// The parent's linked children and the selected one.
class ChildrenCubit extends Cubit<ChildrenState> {
  ChildrenCubit(this._api) : super(const ChildrenLoading());

  final GuardiansApi _api;

  Future<void> load({String? select}) async {
    final previous = switch (state) {
      ChildrenLoaded(:final selectedId) => selectedId,
      _ => null,
    };
    emit(const ChildrenLoading());
    try {
      final children = await _api.children();
      emit(ChildrenLoaded(children, selectedId: select ?? previous));
    } on GuardianException catch (e) {
      emit(ChildrenFailed(e.failure));
    }
  }

  void select(String id) {
    if (state case ChildrenLoaded(:final children)) {
      emit(ChildrenLoaded(children, selectedId: id));
    }
  }
}
