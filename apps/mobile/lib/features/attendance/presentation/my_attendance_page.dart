import 'package:equatable/equatable.dart';
import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/ui/responsive.dart';
import '../data/attendance_api.dart';
import '../data/attendance_models.dart';

sealed class MyAttendanceState extends Equatable {
  const MyAttendanceState();

  @override
  List<Object?> get props => [];
}

final class MyAttendanceLoading extends MyAttendanceState {
  const MyAttendanceLoading();
}

final class MyAttendanceFailed extends MyAttendanceState {
  const MyAttendanceFailed(this.failure);

  final AttendanceFailure failure;

  @override
  List<Object?> get props => [failure];
}

final class MyAttendanceLoaded extends MyAttendanceState {
  const MyAttendanceLoaded(this.counts, this.records);

  final StatusCounts counts;
  final MyRecordPage records;

  @override
  List<Object?> get props => [counts, records];
}

/// The student's recap (active year) and latest records.
class MyAttendanceCubit extends Cubit<MyAttendanceState> {
  MyAttendanceCubit(this._api, {this.studentId})
    : super(const MyAttendanceLoading());

  final AttendanceApi _api;

  /// A linked child (parents); null for the caller.
  final String? studentId;

  Future<void> load() async {
    emit(const MyAttendanceLoading());
    try {
      final recap = _api.myRecap(studentId: studentId);
      final records = _api.myRecords(studentId: studentId);
      emit(MyAttendanceLoaded(await recap, await records));
    } on AttendanceException catch (e) {
      emit(MyAttendanceFailed(e.failure));
    }
  }
}

/// "Kehadiran saya": counts per status and the latest records (or a linked
/// child's, "Kehadiran anak", with [studentId]).
class MyAttendancePage extends StatelessWidget {
  const MyAttendancePage({super.key, this.studentId});

  final String? studentId;

  @override
  Widget build(BuildContext context) {
    return BlocProvider(
      create: (context) =>
          MyAttendanceCubit(context.read<AttendanceApi>(), studentId: studentId)
            ..load(),
      child: Scaffold(
        appBar: AppBar(
          title: Text(studentId == null ? 'Kehadiran Saya' : 'Kehadiran Anak'),
        ),
        body: BlocBuilder<MyAttendanceCubit, MyAttendanceState>(
          builder: (context, state) => ResponsiveBody(
            child: switch (state) {
              MyAttendanceLoading() => const Center(
                child: CircularProgressIndicator(),
              ),
              MyAttendanceFailed(:final failure) => Center(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(attendanceMessage(failure)),
                    const SizedBox(height: 12),
                    OutlinedButton(
                      onPressed: () => context.read<MyAttendanceCubit>().load(),
                      child: const Text('Coba lagi'),
                    ),
                  ],
                ),
              ),
              MyAttendanceLoaded(:final counts, :final records) =>
                RefreshIndicator(
                  onRefresh: () => context.read<MyAttendanceCubit>().load(),
                  child: ListView(
                    padding: const EdgeInsets.all(16),
                    children: [
                      Text(
                        'Tahun ajaran aktif',
                        style: Theme.of(context).textTheme.titleMedium,
                      ),
                      const SizedBox(height: 8),
                      Wrap(
                        spacing: 8,
                        runSpacing: 8,
                        children: [
                          for (final s in AttendanceStatus.values)
                            Chip(label: Text('${s.label}: ${counts[s]}')),
                        ],
                      ),
                      const SizedBox(height: 16),
                      if (records.items.isEmpty)
                        const Text('Belum ada catatan kehadiran')
                      else
                        for (final r in records.items)
                          ListTile(
                            contentPadding: EdgeInsets.zero,
                            title: Text(r.subjectName),
                            subtitle: Text(
                              '${formatDate(r.date)} · ${r.className}',
                            ),
                            trailing: Text(r.record.status.label),
                          ),
                    ],
                  ),
                ),
            },
          ),
        ),
      ),
    );
  }
}
