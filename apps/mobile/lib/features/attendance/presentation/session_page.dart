import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';
import 'package:qr_flutter/qr_flutter.dart';

import '../../../core/realtime/realtime_client.dart';
import '../../../core/ui/responsive.dart';
import '../data/attendance_api.dart';
import '../data/attendance_models.dart';
import 'session_cubit.dart';

/// Roster of one attendance session. Managers pick a status per student,
/// save, and close the session; QR sessions show the rotating code. Updates
/// from students scanning arrive live.
class SessionPage extends StatelessWidget {
  const SessionPage({super.key, required this.sessionId});

  final String sessionId;

  @override
  Widget build(BuildContext context) {
    return BlocProvider(
      create: (context) => SessionCubit(
        context.read<AttendanceApi>(),
        sessionId,
        events: context.read<RealtimeClient?>()?.events,
      )..load(),
      child: BlocConsumer<SessionCubit, SessionState>(
        listenWhen: (_, s) => s is SessionLoaded && s.error != null,
        listener: (context, state) {
          final error = (state as SessionLoaded).error!;
          ScaffoldMessenger.of(context)
              .showSnackBar(SnackBar(content: Text(attendanceMessage(error))));
        },
        builder: (context, state) => Scaffold(
          appBar: AppBar(
            title: Text(
              switch (state) {
                SessionLoaded(:final detail) =>
                  '${detail.session.subjectName} · ${detail.session.className}',
                _ => 'Presensi',
              },
              maxLines: 1,
              overflow: TextOverflow.ellipsis,
            ),
          ),
          body: switch (state) {
            SessionLoading() => const Center(
              child: CircularProgressIndicator(),
            ),
            SessionFailed(:final failure) => ResponsiveBody(
              child: Center(
                child: Column(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(attendanceMessage(failure)),
                    const SizedBox(height: 12),
                    OutlinedButton(
                      onPressed: () => context.read<SessionCubit>().load(),
                      child: const Text('Coba lagi'),
                    ),
                  ],
                ),
              ),
            ),
            SessionLoaded(:final detail) => ResponsiveBody(
              // The action bar below handles the bottom inset.
              bottom: !detail.session.canManage,
              child: _Roster(state: state),
            ),
          },
          bottomNavigationBar: switch (state) {
            SessionLoaded(:final detail) when detail.session.canManage =>
              _Actions(state: state),
            _ => null,
          },
        ),
      ),
    );
  }
}

class _Roster extends StatelessWidget {
  const _Roster({required this.state});

  final SessionLoaded state;

  @override
  Widget build(BuildContext context) {
    final session = state.detail.session;
    final theme = Theme.of(context);
    final recorded = state.detail.roster
        .where((e) => state.statusOf(e) != null)
        .length;
    return ListView(
      padding: const EdgeInsets.only(bottom: 24),
      children: [
        ListTile(
          title: Text(formatDate(session.date)),
          subtitle: Text(
            '${session.method.label} · '
            '${session.isOpen ? 'Dibuka' : 'Ditutup'} · '
            '$recorded/${state.detail.roster.length} tercatat',
          ),
        ),
        if (state.qr case final qr?)
          LayoutBuilder(
            builder: (context, constraints) {
              // Fits narrow phones and short landscape screens.
              final side = [
                constraints.maxWidth - 64,
                MediaQuery.sizeOf(context).height * 0.5,
                320.0,
              ].reduce((a, b) => a < b ? a : b).clamp(120.0, 320.0);
              return Center(
                child: Card(
                  child: Padding(
                    padding: const EdgeInsets.all(16),
                    child: Column(
                      children: [
                        QrImageView(
                          key: const Key('session-qr'),
                          data: qr.token,
                          size: side,
                          backgroundColor: Colors.white,
                        ),
                        const SizedBox(height: 8),
                        SizedBox(
                          width: side,
                          child: Text(
                            'Siswa memindai kode ini. Kode berganti otomatis.',
                            style: theme.textTheme.bodySmall,
                            textAlign: TextAlign.center,
                          ),
                        ),
                      ],
                    ),
                  ),
                ),
              );
            },
          ),
        if (state.detail.roster.isEmpty)
          const Padding(
            padding: EdgeInsets.all(24),
            child: Center(child: Text('Belum ada siswa di kelas ini')),
          ),
        for (final entry in state.detail.roster)
          _StudentTile(
            entry: entry,
            status: state.statusOf(entry),
            edited: state.edits.containsKey(entry.student.id),
            enabled: session.canManage && !state.busy,
          ),
      ],
    );
  }
}

class _StudentTile extends StatelessWidget {
  const _StudentTile({
    required this.entry,
    required this.status,
    required this.edited,
    required this.enabled,
  });

  final RosterEntry entry;
  final AttendanceStatus? status;
  final bool edited;
  final bool enabled;

  @override
  Widget build(BuildContext context) {
    final source = entry.record?.source;
    return ListTile(
      title: Text(entry.student.name),
      subtitle: Wrap(
        spacing: 6,
        children: [
          for (final s in AttendanceStatus.values)
            ChoiceChip(
              label: Text(s.label),
              selected: status == s,
              visualDensity: VisualDensity.compact,
              onSelected: enabled
                  ? (_) => context.read<SessionCubit>().setStatus(
                      entry.student.id,
                      s,
                    )
                  : null,
            ),
        ],
      ),
      trailing: edited
          ? const Icon(Icons.edit_outlined, semanticLabel: 'Belum disimpan')
          : source == RecordSource.qr
          ? const Icon(Icons.qr_code_2, semanticLabel: 'Pindai QR')
          : null,
    );
  }
}

class _Actions extends StatelessWidget {
  const _Actions({required this.state});

  final SessionLoaded state;

  @override
  Widget build(BuildContext context) {
    final cubit = context.read<SessionCubit>();
    final open = state.detail.session.isOpen;
    final markAll = IconButton(
      tooltip: 'Tandai sisanya hadir',
      onPressed: state.busy ? null : cubit.markUnrecordedPresent,
      icon: const Icon(Icons.done_all),
    );
    final save = FilledButton(
      onPressed: state.edits.isEmpty || state.busy ? null : cubit.save,
      child: Text(
        state.edits.isEmpty ? 'Tersimpan' : 'Simpan (${state.edits.length})',
        overflow: TextOverflow.ellipsis,
      ),
    );
    final closeButton = OutlinedButton(
      onPressed: state.busy
          ? null
          : () async {
              final ok = await showDialog<bool>(
                context: context,
                builder: (context) => AlertDialog(
                  title: const Text('Tutup sesi?'),
                  content: const Text(
                    'Siswa yang belum tercatat akan ditandai Alpa.',
                  ),
                  actions: [
                    TextButton(
                      onPressed: () => Navigator.pop(context, false),
                      child: const Text('Batal'),
                    ),
                    FilledButton(
                      onPressed: () => Navigator.pop(context, true),
                      child: const Text('Tutup sesi'),
                    ),
                  ],
                ),
              );
              if (ok ?? false) await cubit.closeSession();
            },
      child: const Text('Tutup sesi', overflow: TextOverflow.ellipsis),
    );
    return SafeArea(
      child: MaxWidth(
        child: Padding(
          padding: const EdgeInsets.all(12),
          child: LayoutBuilder(
            builder: (context, constraints) {
              final narrow =
                  constraints.maxWidth < 420 ||
                  MediaQuery.textScalerOf(context).scale(10) > 13;
              if (narrow) {
                return Column(
                  mainAxisSize: MainAxisSize.min,
                  crossAxisAlignment: CrossAxisAlignment.stretch,
                  children: [
                    Row(
                      children: [
                        if (open) markAll,
                        Expanded(child: save),
                      ],
                    ),
                    if (open) ...[const SizedBox(height: 8), closeButton],
                  ],
                );
              }
              return Row(
                children: [
                  if (open) markAll,
                  Expanded(child: save),
                  if (open) ...[const SizedBox(width: 8), closeButton],
                ],
              );
            },
          ),
        ),
      ),
    );
  }
}
