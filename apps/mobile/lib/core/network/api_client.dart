import 'package:dio/dio.dart';

/// Thin wrapper around Dio configured for the EduTracer API.
///
/// Auth (access/refresh tokens in secure storage) is added in M1 as an
/// interceptor here, so feature code never handles tokens directly.
class ApiClient {
  ApiClient({required String baseUrl, Dio? dio})
    : dio =
          dio ??
          Dio(
            BaseOptions(
              baseUrl: baseUrl,
              connectTimeout: const Duration(seconds: 5),
              receiveTimeout: const Duration(seconds: 15),
              headers: {'Accept': 'application/json'},
            ),
          );

  final Dio dio;
}
