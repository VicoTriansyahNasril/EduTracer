import 'package:equatable/equatable.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../data/grade_models.dart';
import '../data/grades_api.dart';

sealed class MyGradesState extends Equatable {
  const MyGradesState();

  @override
  List<Object?> get props => [];
}

final class MyGradesLoading extends MyGradesState {
  const MyGradesLoading();
}

final class MyGradesFailed extends MyGradesState {
  const MyGradesFailed(this.failure);

  final GradeFailure failure;

  @override
  List<Object?> get props => [failure];
}

final class MyGradesLoaded extends MyGradesState {
  const MyGradesLoaded(this.grades);

  final MyGrades grades;

  @override
  List<Object?> get props => [grades];
}

/// The student's scores per subject in one term (default: the current one).
class MyGradesCubit extends Cubit<MyGradesState> {
  MyGradesCubit(this._api) : super(const MyGradesLoading());

  final GradesApi _api;
  String? _termId;

  Future<void> load({String? termId}) async {
    _termId = termId ?? _termId;
    emit(const MyGradesLoading());
    try {
      emit(MyGradesLoaded(await _api.myGrades(termId: _termId)));
    } on GradeException catch (e) {
      emit(MyGradesFailed(e.failure));
    }
  }

  Future<void> reload() => load();
}
