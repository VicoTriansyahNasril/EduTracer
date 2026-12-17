import 'package:flutter/material.dart';
import 'package:flutter_bloc/flutter_bloc.dart';

import '../../../core/ui/responsive.dart';
import '../../attendance/presentation/open_session_sheet.dart';
import '../../auth/data/auth_models.dart';
import '../data/schedule_api.dart';
import '../data/schedule_models.dart';
import 'schedule_cubit.dart';

/// Weekly schedule of the signed-in user as teacher ("Jadwal Mengajar") or
/// student ("Jadwal Pelajaran"). Tabs Senin–Sabtu, plus Minggu when it has
/// slots; opens on [today].
class SchedulePage extends StatelessWidget {
  const SchedulePage({
    super.key,
    required this.role,
    this.today,
    this.studentId,
  });

  final SchoolRole role;

  /// A linked child's schedule (parents); read only.
  final String? studentId;

  /// Defaults to the current day; injectable for tests.
  final Weekday? today;

  static String titleFor(SchoolRole role) =>
      role == SchoolRole.teacher ? 'Jadwal Mengajar' : 'Jadwal Pelajaran';

  @override
  Widget build(BuildContext context) {
    return BlocProvider(
      create: (context) =>
          ScheduleCubit(context.read<ScheduleApi>(), role, studentId: studentId)
            ..load(),
      child: Scaffold(
        appBar: AppBar(title: Text(titleFor(role))),
        // SafeArea + max width: tabs and slots stay clear of notches, side
        // insets (landscape) and the home indicator.
        body: ResponsiveBody(
          child: BlocBuilder<ScheduleCubit, ScheduleState>(
            builder: (context, state) => switch (state) {
              ScheduleLoading() => const Center(
                child: CircularProgressIndicator(),
              ),
              ScheduleError(:final failure) => _ErrorView(failure: failure),
              ScheduleLoaded(:final schedule) when !schedule.hasActiveYear =>
                const _Message(
                  icon: Icons.event_busy_outlined,
                  text: 'Belum ada tahun ajaran aktif',
                ),
              ScheduleLoaded(:final schedule) => _WeekView(
                schedule: schedule,
                role: role,
                today: today ?? Weekday.of(DateTime.now()),
              ),
            },
          ),
        ),
      ),
    );
  }
}

class _WeekView extends StatelessWidget {
  const _WeekView({
    required this.schedule,
    required this.role,
    required this.today,
  });

  final WeeklySchedule schedule;
  final SchoolRole role;
  final Weekday today;

  @override
  Widget build(BuildContext context) {
    final days = [
      for (final d in Weekday.values)
        if (d != Weekday.sunday || schedule.slotsFor(d).isNotEmpty) d,
    ];
    final initial = days.indexOf(today);
    return DefaultTabController(
      length: days.length,
      initialIndex: initial < 0 ? 0 : initial,
      child: Column(
        children: [
          TabBar(
            isScrollable: true,
            tabAlignment: TabAlignment.start,
            tabs: [for (final d in days) Tab(text: d.label)],
          ),
          Expanded(
            child: TabBarView(
              children: [
                for (final d in days)
                  _DayList(slots: schedule.slotsFor(d), role: role),
              ],
            ),
          ),
        ],
      ),
    );
  }
}

class _DayList extends StatelessWidget {
  const _DayList({required this.slots, required this.role});

  final List<ScheduleSlot> slots;
  final SchoolRole role;

  @override
  Widget build(BuildContext context) {
    if (slots.isEmpty) {
      return const _Message(
        icon: Icons.event_available_outlined,
        text: 'Tidak ada jadwal',
      );
    }
    return ListView.separated(
      padding: const EdgeInsets.symmetric(vertical: 8),
      itemCount: slots.length,
      separatorBuilder: (_, _) => const Divider(height: 1),
      itemBuilder: (context, i) => _SlotTile(slot: slots[i], role: role),
    );
  }
}

class _SlotTile extends StatelessWidget {
  const _SlotTile({required this.slot, required this.role});

  final ScheduleSlot slot;
  final SchoolRole role;

  @override
  Widget build(BuildContext context) {
    final who = role == SchoolRole.teacher
        ? 'Kelas ${slot.className}'
        : (slot.teacherName ?? 'Guru belum ditentukan');
    final room = slot.room;
    final canTakeAttendance =
        role == SchoolRole.teacher && slot.classSubjectId != null;
    return ListTile(
      leading: SizedBox(
        width: 96,
        child: Text(
          slot.timeRange,
          style: Theme.of(context).textTheme.titleSmall,
        ),
      ),
      title: Text(slot.subjectName),
      subtitle: Text(room == null ? who : '$who · Ruang $room'),
      trailing: canTakeAttendance
          ? const Icon(Icons.how_to_reg_outlined, semanticLabel: 'Presensi')
          : null,
      onTap: canTakeAttendance
          ? () => OpenSessionSheet.show(
              context,
              classSubjectId: slot.classSubjectId!,
              // Only today's slot can be tied to the slot; other days open
              // an ad hoc session for today.
              scheduleId: slot.day == Weekday.of(DateTime.now())
                  ? slot.id
                  : null,
              title: '${slot.subjectName} · Kelas ${slot.className}',
            )
          : null,
    );
  }
}

class _ErrorView extends StatelessWidget {
  const _ErrorView({required this.failure});

  final ScheduleFailure failure;

  @override
  Widget build(BuildContext context) {
    final message = switch (failure) {
      ScheduleFailure.forbidden => 'Anda tidak memiliki akses ke jadwal ini.',
      ScheduleFailure.network => 'Tidak dapat terhubung ke server.',
      ScheduleFailure.unknown => 'Terjadi kesalahan. Coba lagi nanti.',
    };
    return Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Text(message, textAlign: TextAlign.center),
            const SizedBox(height: 12),
            FilledButton(
              onPressed: () => context.read<ScheduleCubit>().load(),
              child: const Text('Coba lagi'),
            ),
          ],
        ),
      ),
    );
  }
}

class _Message extends StatelessWidget {
  const _Message({required this.icon, required this.text});

  final IconData icon;
  final String text;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    return Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(24),
        child: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            Icon(icon, size: 48, color: theme.colorScheme.outline),
            const SizedBox(height: 8),
            Text(
              text,
              style: theme.textTheme.titleMedium,
              textAlign: TextAlign.center,
            ),
          ],
        ),
      ),
    );
  }
}
