import 'package:dio/dio.dart';

import '../../auth/data/auth_models.dart';
import 'schedule_models.dart';

enum ScheduleFailure { forbidden, network, unknown }

class ScheduleException implements Exception {
  const ScheduleException(this.failure);

  final ScheduleFailure failure;

  @override
  String toString() => 'ScheduleException($failure)';
}

/// Calls the schedule endpoints with the authenticated [Dio].
class ScheduleApi {
  ScheduleApi(this._dio);

  final Dio _dio;

  /// The caller's weekly schedule as [role] (`teacher` or `student`), or a
  /// linked child's ([studentId], parents).
  Future<WeeklySchedule> weekly(SchoolRole role, {String? studentId}) async {
    try {
      final res = await _dio.get<Map<String, Object?>>(
        '/v1/schedule',
        queryParameters: {'as': role.wire, 'student_id': ?studentId},
      );
      return WeeklySchedule.fromJson(res.data!);
    } on DioException catch (e) {
      throw ScheduleException(_failureFrom(e));
    }
  }
}

ScheduleFailure _failureFrom(DioException e) {
  final status = e.response?.statusCode;
  if (status == null) {
    return switch (e.type) {
      DioExceptionType.connectionError ||
      DioExceptionType.connectionTimeout ||
      DioExceptionType.receiveTimeout ||
      DioExceptionType.sendTimeout => ScheduleFailure.network,
      _ => ScheduleFailure.unknown,
    };
  }
  return status == 403 ? ScheduleFailure.forbidden : ScheduleFailure.unknown;
}
